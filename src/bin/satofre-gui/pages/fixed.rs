//! Despesas fixas: status do mês (pago/pendente), pagar e desfazer, cadastro.

use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use satofre::db;

use crate::app::SatofreApp;
use crate::dialogs::{self, Pending};
use crate::theme::*;
use crate::{fmt, widgets};

enum Act {
    New,
    Edit(db::FixedRow),
    Delete(db::FixedRow),
    Pay(db::FixedRow),
    Undo(db::FixedRow, i64),
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let hide = app.hide;
    let paid = app.month_data().map(|m| m.fixed_paid.clone()).unwrap_or_default();
    let month = app.month.clone();
    let Some(d) = &app.data else { return };
    let mut act: Option<Act> = None;
    let mut new_month: Option<String> = None;

    let active: Vec<&db::FixedRow> = d.fixed.iter().filter(|f| f.enabled).collect();
    let brl = |f: &db::FixedRow| if f.account_kind == "btc" { 0 } else { f.amount };
    let total: i64 = active.iter().map(|f| brl(f)).sum();
    let paid_total: i64 = active.iter().filter(|f| paid.contains_key(&f.id)).map(|f| brl(f)).sum();
    let pending: Vec<&&db::FixedRow> = active.iter().filter(|f| !paid.contains_key(&f.id)).collect();

    ui.horizontal(|ui| {
        let mut m = month.clone();
        if widgets::month_picker(ui, &mut m) {
            new_month = Some(m);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(primary("+ Nova despesa fixa")).clicked() {
                act = Some(Act::New);
            }
        });
    });
    ui.columns(3, |c| {
        widgets::stat(&mut c[0], "Total mensal", &fmt::brl(hide, total), &format!("{} despesas ativas", active.len()), TEXT);
        widgets::stat(&mut c[1], "Pago no mês", &fmt::brl(hide, paid_total), "", GREEN);
        widgets::stat(
            &mut c[2],
            "Falta pagar",
            &fmt::brl(hide, total - paid_total),
            &if pending.is_empty() { "tudo pago ✓".to_string() } else { format!("{} pendente(s)", pending.len()) },
            if pending.is_empty() { GREEN } else { WARM },
        );
    });
    ui.add_space(4.0);

    if d.fixed.is_empty() {
        widgets::empty(ui, "↻", "Nenhuma despesa fixa", "Cadastre contas que se repetem todo mês (aluguel, plano, assinaturas) e marque como pagas com um clique.");
    } else {
        card().inner_margin(8).show(ui, |ui| {
            let wide = ui.available_width() > 820.0;
            let mut tb = TableBuilder::new(ui)
                .striped(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(40.0))
                .column(Column::remainder().at_least(120.0).clip(true))
                .column(Column::initial(110.0).clip(true));
            if wide {
                tb = tb.column(Column::initial(100.0).clip(true));
            }
            tb.column(Column::exact(110.0))
                .column(Column::exact(96.0))
                .column(Column::exact(110.0))
                .header(26.0, |mut h| {
                    for t in ["Dia", "Despesa", "Categoria", "Conta", "Valor", "Status", ""] {
                        if t == "Conta" && !wide {
                            continue;
                        }
                        h.col(|ui| {
                            ui.label(RichText::new(t).small().strong().color(MUTED));
                        });
                    }
                })
                .body(|body| {
                    body.rows(34.0, d.fixed.len(), |mut row| {
                        let f = &d.fixed[row.index()];
                        let paid_tx = paid.get(&f.id).copied();
                        let dim = !f.enabled;
                        row.col(|ui| {
                            ui.label(RichText::new(format!("{:02}", f.day)).color(MUTED));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&f.name).color(if dim { DIM } else { TEXT }));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&f.category_name).color(DIM));
                        });
                        if wide {
                            row.col(|ui| {
                                ui.label(RichText::new(&f.account_name).color(DIM));
                            });
                        }
                        row.col(|ui| {
                            ui.label(RichText::new(fmt::amount(hide, &f.account_kind, f.amount)).strong());
                        });
                        row.col(|ui| {
                            let (t, c) = if dim {
                                ("inativa", DIM)
                            } else if paid_tx.is_some() {
                                ("✓ pago", GREEN)
                            } else {
                                ("● pendente", WARM)
                            };
                            ui.label(RichText::new(t).color(c).strong());
                        });
                        row.col(|ui| {
                            if f.enabled && paid_tx.is_none() {
                                if ui.add(egui::Button::new(RichText::new("Pagar").strong().color(BG)).fill(GREEN).small()).clicked() {
                                    act = Some(Act::Pay(f.clone()));
                                }
                            }
                            ui.menu_button("⋯", |ui| {
                                if let (true, Some(tx)) = (f.enabled, paid_tx) {
                                    if ui.button("Desfazer pagamento").clicked() {
                                        act = Some(Act::Undo(f.clone(), tx));
                                        ui.close();
                                    }
                                }
                                if ui.button("Editar").clicked() {
                                    act = Some(Act::Edit(f.clone()));
                                    ui.close();
                                }
                                if ui.button("Excluir").clicked() {
                                    act = Some(Act::Delete(f.clone()));
                                    ui.close();
                                }
                            });
                        });
                    });
                });
        });
        ui.label(RichText::new("“Pagar” abre o lançamento já preenchido — dá para ajustar o valor do mês (ex.: promoção) antes de salvar.").small().color(DIM));
    }

    if let Some(m) = new_month {
        app.month = m;
    }
    match act {
        Some(Act::New) => app.dialog = dialogs::new_fixed(app),
        Some(Act::Edit(f)) => app.dialog = dialogs::edit_fixed(&f),
        Some(Act::Pay(f)) => app.dialog = dialogs::pay_fixed(&f, &app.month),
        Some(Act::Undo(f, tx)) => {
            app.dialog = dialogs::confirm(
                "Desfazer pagamento?",
                format!("O lançamento de “{}” em {} será apagado e a despesa volta a pendente.", f.name, fmt::month_long(&app.month)),
                Pending::UndoFixed(tx),
            )
        }
        Some(Act::Delete(f)) => {
            app.dialog = dialogs::confirm(
                "Excluir despesa fixa?",
                format!("“{}” deixa de aparecer nos próximos meses. Lançamentos já pagos continuam nas transações.", f.name),
                Pending::DeleteFixed(f.id),
            )
        }
        None => {}
    }
}
