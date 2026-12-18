//! Preço médio: perfis (ex.: Bitcoin) com posição, resultado, operações por ano e resumo mensal.

use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use satofre::{db, service};

use crate::app::SatofreApp;
use crate::dialogs::{self, Dialog, Pending};
use crate::theme::*;
use crate::{fmt, widgets};

enum Act {
    NewProfile,
    Rename(db::Profile),
    DeleteProfile(db::Profile),
    Open(i64),
    Back,
    NewLine(i64),
    EditLine(db::ProfileLine),
    DeleteLine(db::ProfileLine),
    Year(i32),
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let hide = app.hide;
    let Some(conn) = &app.conn else { return };
    let Some(d) = &app.data else { return };
    let price = d.price();
    let mut act: Option<Act> = None;

    match app.profile_open.and_then(|id| d.profiles.iter().find(|p| p.id == id)) {
        None => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Acompanhe o custo médio das suas compras de BTC por corretora ou estratégia.").color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary("+ Novo perfil")).clicked() {
                        act = Some(Act::NewProfile);
                    }
                });
            });
            if d.profiles.is_empty() {
                widgets::empty(ui, "≋", "Nenhum perfil", "Crie um perfil (ex.: “Bitcoin”) e registre compras e vendas para ver o preço médio.");
            }
            let cols = ((ui.available_width() / 340.0).floor() as usize).clamp(1, 3);
            for chunk in d.profiles.chunks(cols) {
                ui.columns(cols, |c| {
                    for (i, p) in chunk.iter().enumerate() {
                        let lines = db::profile_lines(conn, p.id).unwrap_or_default();
                        let (qty, cost, avg) = service::profile_summary(&lines);
                        card().show(&mut c[i], |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&p.name).size(18.0).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("✕").clicked() {
                                        act = Some(Act::DeleteProfile(p.clone()));
                                    }
                                    if ui.small_button("✎").clicked() {
                                        act = Some(Act::Rename(p.clone()));
                                    }
                                });
                            });
                            widgets::kv(ui, "Quantidade", &fmt::sats(hide, qty), ACCENT);
                            widgets::kv(ui, "Custo total", &fmt::brl(hide, cost), TEXT);
                            widgets::kv(ui, "Preço médio", &fmt::price_brl(avg / 100.0), TEXT);
                            if let (Some(pr), true) = (price, avg > 0.0) {
                                let pc = (pr / (avg / 100.0) - 1.0) * 100.0;
                                let res = (qty as f64 / 1e8 * pr * 100.0).round() as i64 - cost;
                                widgets::kv(ui, "Resultado", &format!("{} ({})", fmt::brl(hide, res), fmt::pct(pc)), if res >= 0 { GREEN } else { RED });
                            }
                            ui.label(RichText::new(format!("{} operações", lines.len())).small().color(DIM));
                            if ui.add_sized([ui.available_width(), 30.0], egui::Button::new("Abrir operações ›")).clicked() {
                                act = Some(Act::Open(p.id));
                            }
                        });
                    }
                });
            }
        }
        Some(p) => {
            let lines = db::profile_lines(conn, p.id).unwrap_or_default();
            let (qty, cost, avg) = service::profile_summary(&lines);
            let mut years: Vec<i32> = lines.iter().filter_map(|l| l.date.get(0..4)?.parse().ok()).collect();
            years.sort();
            years.dedup();
            let now_y: i32 = chrono::Local::now().format("%Y").to_string().parse().unwrap_or(2026);
            let year = app.profile_year.or(years.last().copied()).unwrap_or(now_y);

            ui.horizontal(|ui| {
                if ui.button("‹ perfis").clicked() {
                    act = Some(Act::Back);
                }
                ui.label(RichText::new(&p.name).size(20.0).strong());
                ui.add_space(12.0);
                if ui.button("‹").clicked() {
                    act = Some(Act::Year(year - 1));
                }
                ui.label(RichText::new(year.to_string()).strong());
                if ui.button("›").clicked() {
                    act = Some(Act::Year(year + 1));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary("+ Nova operação")).clicked() {
                        act = Some(Act::NewLine(p.id));
                    }
                });
            });
            ui.columns(4, |c| {
                widgets::stat(&mut c[0], "Posição atual", &fmt::sats(hide, qty), &format!("custo {}", fmt::brl(hide, cost)), ACCENT);
                widgets::stat(&mut c[1], "Preço médio", &fmt::price_brl(avg / 100.0), "por BTC", TEXT);
                let (val, sub, col) = match price {
                    Some(pr) => {
                        let v = (qty as f64 / 1e8 * pr * 100.0).round() as i64;
                        (fmt::brl(hide, v), format!("BTC a {}", fmt::price_brl(pr)), TEXT)
                    }
                    None => ("—".into(), "sem preço".into(), DIM),
                };
                widgets::stat(&mut c[2], "Valor atual", &val, &sub, col);
                let (rv, rs, rc) = match price.filter(|_| avg > 0.0) {
                    Some(pr) => {
                        let res = (qty as f64 / 1e8 * pr * 100.0).round() as i64 - cost;
                        (fmt::brl(hide, res), fmt::pct((pr / (avg / 100.0) - 1.0) * 100.0), if res >= 0 { GREEN } else { RED })
                    }
                    None => ("—".into(), String::new(), DIM),
                };
                widgets::stat(&mut c[3], "Resultado", &rv, &rs, rc);
            });
            ui.add_space(4.0);
            let year_lines: Vec<&db::ProfileLine> = lines.iter().filter(|l| l.date.starts_with(&year.to_string())).collect();
            ui.columns(2, |c| {
                card().inner_margin(8).show(&mut c[0], |ui| {
                    ui.set_min_width(ui.available_width());
                    widgets::section(ui, &format!("Operações de {year}"), &format!("{} linhas", year_lines.len()));
                    if year_lines.is_empty() {
                        ui.label(RichText::new("nenhuma operação neste ano").color(DIM));
                        return;
                    }
                    TableBuilder::new(ui)
                        .striped(true)
                        .id_salt("lines")
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(Column::exact(86.0))
                        .column(Column::exact(96.0))
                        .column(Column::exact(110.0))
                        .column(Column::exact(110.0))
                        .column(Column::exact(120.0))
                        .column(Column::remainder())
                        .column(Column::exact(60.0))
                        .header(24.0, |mut h| {
                            for t in ["Data", "Tipo", "Sats", "Valor", "Preço/BTC", "Comentário", ""] {
                                h.col(|ui| {
                                    ui.label(RichText::new(t).small().strong().color(MUTED));
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(28.0, year_lines.len(), |mut row| {
                                let l = year_lines[row.index()];
                                row.col(|ui| {
                                    ui.label(RichText::new(fmt::date_br(&l.date)).color(MUTED));
                                });
                                row.col(|ui| {
                                    let c = if l.kind == "sell" { RED } else { GREEN };
                                    ui.label(RichText::new(service::line_kind_label(&l.kind)).color(c));
                                });
                                row.col(|ui| {
                                    ui.label(if hide { "••••".into() } else { fmt::int(l.quantity) });
                                });
                                row.col(|ui| {
                                    ui.label(fmt::brl(hide, l.amount));
                                });
                                row.col(|ui| {
                                    let ppb = if l.quantity > 0 { l.amount as f64 / l.quantity as f64 * 1e8 / 100.0 } else { 0.0 };
                                    ui.label(RichText::new(fmt::price_brl(ppb)).color(DIM));
                                });
                                row.col(|ui| {
                                    ui.add(egui::Label::new(RichText::new(&l.comment).color(DIM)).truncate());
                                });
                                row.col(|ui| {
                                    if ui.small_button("✎").clicked() {
                                        act = Some(Act::EditLine(l.clone()));
                                    }
                                    if ui.small_button("✕").clicked() {
                                        act = Some(Act::DeleteLine(l.clone()));
                                    }
                                });
                            });
                        });
                });
                card().show(&mut c[1], |ui| {
                    ui.set_min_width(ui.available_width());
                    widgets::section(ui, &format!("Resumo mensal · {year}"), "");
                    egui::Grid::new("pmonth").num_columns(3).striped(true).spacing([30.0, 4.0]).show(ui, |ui| {
                        ui.label(RichText::new("Mês").small().color(MUTED));
                        ui.label(RichText::new("Compras").small().color(MUTED));
                        ui.label(RichText::new("Vendas").small().color(MUTED));
                        ui.end_row();
                        let (mut tb, mut ts) = (0i64, 0i64);
                        for m in 1..=12 {
                            let key = format!("{year}-{m:02}");
                            let (b, s) = year_lines.iter().filter(|l| l.date.starts_with(&key)).fold((0, 0), |acc, l| {
                                if l.kind == "sell" { (acc.0, acc.1 + l.amount) } else { (acc.0 + l.amount, acc.1) }
                            });
                            tb += b;
                            ts += s;
                            ui.label(fmt::month_short(&key));
                            ui.label(RichText::new(if b > 0 { fmt::brl(hide, b) } else { "—".into() }).color(if b > 0 { GREEN } else { DIM }));
                            ui.label(RichText::new(if s > 0 { fmt::brl(hide, s) } else { "—".into() }).color(if s > 0 { RED } else { DIM }));
                            ui.end_row();
                        }
                        ui.label(RichText::new("Total").strong());
                        ui.label(RichText::new(fmt::brl(hide, tb)).strong());
                        ui.label(RichText::new(fmt::brl(hide, ts)).strong());
                        ui.end_row();
                    });
                });
            });
        }
    }

    match act {
        Some(Act::NewProfile) => app.dialog = Dialog::Profile { id: None, name: String::new(), err: None },
        Some(Act::Rename(p)) => app.dialog = Dialog::Profile { id: Some(p.id), name: p.name, err: None },
        Some(Act::DeleteProfile(p)) => {
            app.dialog = dialogs::confirm(
                "Excluir perfil?",
                format!("O perfil “{}” e todas as suas operações serão apagados.", p.name),
                Pending::DeleteProfile(p.id),
            )
        }
        Some(Act::Open(id)) => {
            app.profile_open = Some(id);
            app.profile_year = None;
        }
        Some(Act::Back) => app.profile_open = None,
        Some(Act::NewLine(id)) => app.dialog = dialogs::new_line(id),
        Some(Act::EditLine(l)) => app.dialog = dialogs::edit_line(&l),
        Some(Act::DeleteLine(l)) => {
            app.dialog = dialogs::confirm(
                "Excluir operação?",
                format!("{} de {} será apagada.", service::line_kind_label(&l.kind), fmt::date_br(&l.date)),
                Pending::DeleteLine(l.id),
            )
        }
        Some(Act::Year(y)) => app.profile_year = Some(y),
        None => {}
    }
}
