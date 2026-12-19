//! Ativos: resumo do portfólio e cards por ativo.

use egui::{RichText, Ui};
use satofre::{db, service};

use crate::app::SatofreApp;
use crate::dialogs::{self, Pending};
use crate::theme::*;
use crate::{fmt, widgets};

enum Act {
    New,
    Edit(db::AssetRow),
    Delete(db::AssetRow),
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let hide = app.hide;
    let Some(conn) = &app.conn else { return };
    let Some(d) = &app.data else { return };
    let (div_brl, div_sats) = satofre::report::daily_dividend(conn);
    let values: Vec<i64> = d.assets.iter().map(|a| service::asset_value_cents(conn, a)).collect();
    let total: i64 = values.iter().sum();
    let mut act: Option<Act> = None;

    ui.horizontal(|ui| {
        if !d.totals.assets_missing_fx.is_empty() {
            ui.label(
                RichText::new(format!("sem câmbio para: {} — use satofre fx MOEDA valor", d.totals.assets_missing_fx.join(", ")))
                    .color(WARM),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(primary("+ Novo ativo")).clicked() {
                act = Some(Act::New);
            }
        });
    });
    ui.columns(3, |c| {
        let sats = d.price().filter(|p| *p > 0.0).map(|p| (total as f64 / 100.0 / p * 1e8).round() as i64).unwrap_or(0);
        widgets::stat(&mut c[0], "Valor do portfólio", &fmt::brl(hide, total), &fmt::sats(hide, sats), TEXT);
        widgets::stat(
            &mut c[1],
            "Renda estimada / dia",
            &fmt::brl_f(hide, div_brl),
            &div_sats.map(|s| format!("{} por dia", fmt::sats(hide, s.round() as i64))).unwrap_or_default(),
            GREEN,
        );
        widgets::stat(&mut c[2], "Renda estimada / mês", &fmt::brl_f(hide, div_brl * satofre::service::TRADING_DAYS_PER_MONTH), &format!("{} ativos", d.assets.len()), GREEN);
    });
    ui.add_space(6.0);

    if d.assets.is_empty() {
        widgets::empty(ui, "◈", "Nenhum ativo", "Cadastre ações, ETFs, cripto ou commodities para somar ao patrimônio.");
    } else {
        widgets::page_scroll(ui, "page", |ui| {
            let cols = ((ui.available_width() / 300.0).floor() as usize).clamp(1, 4);
            for chunk in d.assets.iter().zip(values.iter()).collect::<Vec<_>>().chunks(cols) {
                ui.columns(cols, |c| {
                    for (i, (a, v)) in chunk.iter().enumerate() {
                        card().show(&mut c[i], |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&a.name).size(18.0).strong());
                                ui.label(RichText::new(format!(" {} ", a.kind)).small().color(BG).background_color(BLUE));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("✕").on_hover_text("excluir").clicked() {
                                        act = Some(Act::Delete((*a).clone()));
                                    }
                                    if ui.small_button("✎").on_hover_text("editar / atualizar preço").clicked() {
                                        act = Some(Act::Edit((*a).clone()));
                                    }
                                });
                            });
                            ui.label(RichText::new(fmt::brl(hide, **v)).size(22.0).strong().color(ACCENT));
                            let pct = if total > 0 { **v as f64 / total as f64 * 100.0 } else { 0.0 };
                            ui.label(RichText::new(format!("{:.1}% do portfólio", pct).replace('.', ",")).small().color(DIM));
                            ui.separator();
                            let qty = if hide { "••••".into() } else { fmt::dec(a.quantity, 4) };
                            widgets::kv(ui, "Quantidade", &qty, TEXT);
                            widgets::kv(ui, "Preço", &format!("{} {}", a.currency, fmt::dec(a.price, 2)), TEXT);
                            if a.dividend_per_share > 0.0 {
                                widgets::kv(ui, "Dividendo/dia por ação", &format!("{} {}", a.currency, fmt::dec(a.dividend_per_share, 4)), GREEN);
                            }
                        });
                    }
                });
            }
        });
    }

    match act {
        Some(Act::New) => app.dialog = dialogs::new_asset(),
        Some(Act::Edit(a)) => app.dialog = dialogs::edit_asset(&a),
        Some(Act::Delete(a)) => {
            app.dialog = dialogs::confirm("Excluir ativo?", format!("“{}” será removido do portfólio.", a.name), Pending::DeleteAsset(a.id))
        }
        None => {}
    }
}
