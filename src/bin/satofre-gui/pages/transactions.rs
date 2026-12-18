//! Transações: filtros, totais do filtro e tabela com edição/exclusão.

use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use satofre::db;
use satofre::service::TxKind;

use crate::app::SatofreApp;
use crate::dialogs::{self, Pending};
use crate::theme::*;
use crate::{fmt, widgets};

enum Act {
    New(TxKind),
    Edit(db::TxRow),
    Delete(db::TxRow),
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let hide = app.hide;
    let Some(d) = &app.data else { return };
    let mut act: Option<Act> = None;
    let f = &mut app.tx_filter;

    // ---- barra de filtros
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut f.search)
                .hint_text("🔍 buscar descrição, categoria ou conta")
                .desired_width(280.0),
        );
        let acc_label = f
            .account
            .and_then(|id| d.accounts_lite.iter().find(|a| a.id == id))
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "todas as contas".into());
        egui::ComboBox::from_id_salt("facc").selected_text(acc_label).width(160.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut f.account, None, "todas as contas");
            for a in &d.accounts_lite {
                ui.selectable_value(&mut f.account, Some(a.id), &a.name);
            }
        });
        let cat_label = f.category.clone().unwrap_or_else(|| "todas as categorias".into());
        egui::ComboBox::from_id_salt("fcat").selected_text(cat_label).width(170.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut f.category, None, "todas as categorias");
            for c in &d.categories {
                ui.selectable_value(&mut f.category, Some(c.clone()), c);
            }
        });
        let mut month_on = f.month.is_some();
        if ui.checkbox(&mut month_on, "só o mês").changed() {
            f.month = if month_on { Some(app.month.clone()) } else { None };
        }
        if let Some(m) = &mut f.month {
            widgets::month_picker(ui, m);
        }
        if (!f.search.is_empty() || f.account.is_some() || f.category.is_some() || f.kind != 0 || f.month.is_some())
            && ui.small_button("limpar filtros").clicked()
        {
            *f = Default::default();
        }
    });
    ui.horizontal(|ui| {
        if let Some(i) = widgets::tabs(ui, &["Todas", "Despesas", "Receitas", "Transferências"], f.kind as usize) {
            f.kind = i as u8;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(primary("+ Nova transação")).clicked() {
                act = Some(Act::New(match f.kind {
                    2 => TxKind::Income,
                    3 => TxKind::Transfer,
                    _ => TxKind::Expense,
                }));
            }
        });
    });

    // ---- aplica filtros
    let q = f.search.to_lowercase();
    let rows: Vec<&db::TxRow> = d
        .txs
        .iter()
        .filter(|t| f.account.is_none_or(|a| t.account_id == a))
        .filter(|t| f.category.as_ref().is_none_or(|c| &t.category == c))
        .filter(|t| f.month.as_ref().is_none_or(|m| t.date.starts_with(m.as_str())))
        .filter(|t| match f.kind {
            1 => t.amount < 0 && t.pair_id.is_none(),
            2 => t.amount > 0 && t.pair_id.is_none(),
            3 => t.pair_id.is_some(),
            _ => true,
        })
        .filter(|t| {
            q.is_empty()
                || t.description.to_lowercase().contains(&q)
                || t.category.to_lowercase().contains(&q)
                || t.account.to_lowercase().contains(&q)
        })
        .collect();
    let (mut inc, mut exp) = (0i64, 0i64);
    for t in rows.iter().filter(|t| t.kind != "btc" && !t.excluded) {
        if t.amount >= 0 { inc += t.amount } else { exp -= t.amount }
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} lançamentos", rows.len())).color(MUTED));
        ui.label(RichText::new(format!("receitas {}", fmt::brl(hide, inc))).color(GREEN));
        ui.label(RichText::new(format!("despesas {}", fmt::brl(hide, exp))).color(RED));
        ui.label(RichText::new("(em reais, sem transferências/excluídos)").small().color(DIM));
    });
    ui.add_space(4.0);

    if rows.is_empty() {
        widgets::empty(
            ui,
            "⇄",
            if d.txs.is_empty() { "Nenhuma transação ainda" } else { "Nada encontrado com esses filtros" },
            if d.txs.is_empty() { "Clique em “+ Nova transação” para lançar a primeira." } else { "Ajuste ou limpe os filtros." },
        );
    } else {
        card().inner_margin(8).show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(false)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(88.0))
                .column(Column::remainder().at_least(130.0).clip(true))
                .column(Column::initial(130.0).clip(true))
                .column(Column::initial(115.0).clip(true))
                .column(Column::exact(130.0))
                .column(Column::exact(76.0))
                .header(26.0, |mut h| {
                    for t in ["Data", "Descrição", "Categoria", "Conta", "Valor", ""] {
                        h.col(|ui| {
                            ui.label(RichText::new(t).small().strong().color(MUTED));
                        });
                    }
                })
                .body(|body| {
                    body.rows(30.0, rows.len(), |mut row| {
                        let t = rows[row.index()];
                        row.col(|ui| {
                            ui.label(RichText::new(fmt::date_br(&t.date)).color(MUTED));
                        });
                        row.col(|ui| {
                            let mut txt = String::new();
                            if t.pair_id.is_some() {
                                txt.push_str("⇄ ");
                            }
                            if t.fixed_expense_id.is_some() {
                                txt.push_str("↻ ");
                            }
                            txt.push_str(&t.description);
                            let r = ui.add(egui::Label::new(RichText::new(txt).color(if t.excluded { MUTED } else { TEXT })).truncate().sense(egui::Sense::click()));
                            if r.double_clicked() {
                                act = Some(Act::Edit(t.clone()));
                            }
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&t.category).color(DIM));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&t.account).color(DIM));
                        });
                        row.col(|ui| {
                            let col = if t.excluded { MUTED } else if t.amount < 0 { RED } else { GREEN };
                            ui.label(RichText::new(fmt::amount(hide, &t.kind, t.amount)).color(col).strong());
                        });
                        row.col(|ui| {
                            if ui.small_button("✎").on_hover_text("editar").clicked() {
                                act = Some(Act::Edit(t.clone()));
                            }
                            if ui.small_button("✕").on_hover_text("excluir").clicked() {
                                act = Some(Act::Delete(t.clone()));
                            }
                        });
                    });
                });
        });
    }

    match act {
        Some(Act::New(k)) => app.dialog = dialogs::new_tx(app, k),
        Some(Act::Edit(t)) => app.dialog = dialogs::edit_tx(app, &t),
        Some(Act::Delete(t)) => {
            let extra = if t.pair_id.is_some() { " (transferência: as duas pernas)" } else { "" };
            app.dialog = dialogs::confirm(
                "Excluir transação?",
                format!("“{}” de {} será apagada{extra}.", t.description, fmt::date_br(&t.date)),
                Pending::DeleteTx(t.id),
            );
        }
        None => {}
    }
}
