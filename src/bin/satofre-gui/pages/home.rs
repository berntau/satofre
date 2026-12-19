//! Início: patrimônio, ações rápidas, contas, mês atual e últimas transações.

use egui::{RichText, Ui};
use satofre::db;
use satofre::service::TxKind;

use crate::app::{Page, ReportTab, SatofreApp};
use crate::dialogs::{self, Dialog};
use crate::theme::*;
use crate::{fmt, widgets};

enum Act {
    Tx(TxKind),
    Account,
    Goto(Page),
    Indicators,
    Edit(db::TxRow),
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let hide = app.hide;
    let month = app.month.clone();
    let (income, expense, paid_n) = match app.month_data() {
        Some(m) => (
            m.report.as_ref().map(|r| r.income_cents).unwrap_or(0),
            m.report.as_ref().map(|r| r.expense_cents).unwrap_or(0),
            m.fixed_paid.len(),
        ),
        None => (0, 0, 0),
    };
    let Some(d) = &app.data else { return };
    let t = &d.totals;
    let price = d.price();
    let btc_brl = price.map(|p| (t.btc_sats as f64 / 1e8 * p * 100.0).round() as i64).unwrap_or(0);
    let pct_btc = if t.total_brl_cents > 0 { btc_brl as f64 / t.total_brl_cents as f64 * 100.0 } else { 0.0 };
    let verdict = super::indicators::verdict(&d.indicators);
    let pending_n = d.fixed.iter().filter(|f| f.enabled).count().saturating_sub(paid_n);
    let mut act: Option<Act> = None;

    widgets::page_scroll(ui, "page", |ui| {
        if d.accounts.is_empty() {
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Bem-vindo ao satofre!").size(20.0).strong());
                ui.label(RichText::new("Comece criando suas contas: uma de dinheiro (ex.: sua conta do banco) e uma de bitcoin (ex.: Carteira BTC). Depois é só lançar despesas e receitas — tudo é convertido em sats pelo preço do dia.").color(MUTED));
                ui.add_space(6.0);
                if ui.add(primary("+ Criar primeira conta")).clicked() {
                    act = Some(Act::Account);
                }
            });
            ui.add_space(10.0);
        }

        ui.columns(4, |c| {
            widgets::stat(&mut c[0], "Patrimônio total", &fmt::brl(hide, t.total_brl_cents), &fmt::sats(hide, t.total_sats), TEXT);
            widgets::stat(
                &mut c[1],
                "Bitcoin",
                &fmt::sats(hide, t.btc_sats),
                &format!("{} · {:.0}% do patrimônio", fmt::brl(hide, btc_brl), pct_btc),
                ACCENT,
            );
            widgets::stat(&mut c[2], "Dinheiro (contas)", &fmt::brl(hide, t.fiat_cents), "saldo das contas em reais", TEXT);
            widgets::stat(&mut c[3], "Ativos", &fmt::brl(hide, t.assets_cents), "ações, ETFs e outros", TEXT);
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("−  Despesa").strong().color(BG)).fill(RED)).clicked() {
                act = Some(Act::Tx(TxKind::Expense));
            }
            if ui.add(egui::Button::new(RichText::new("+  Receita").strong().color(BG)).fill(GREEN)).clicked() {
                act = Some(Act::Tx(TxKind::Income));
            }
            if ui.add(egui::Button::new(RichText::new("⇄  Transferência / comprar BTC").strong().color(BG)).fill(BLUE)).clicked() {
                act = Some(Act::Tx(TxKind::Transfer));
            }
            if ui.button("+ Conta").clicked() {
                act = Some(Act::Account);
            }
        });
        ui.add_space(6.0);

        ui.columns(2, |c| {
            card().show(&mut c[0], |ui| {
                ui.set_min_width(ui.available_width());
                widgets::section(ui, "Contas", &format!("{} contas", d.accounts.len()));
                ui.add_space(4.0);
                for a in &d.accounts {
                    ui.horizontal(|ui| {
                        let (badge, col) = if a.kind == "btc" { ("BTC", ACCENT) } else { (a.currency.as_str(), BLUE) };
                        ui.label(RichText::new(format!(" {badge} ")).small().strong().color(BG).background_color(col));
                        ui.label(&a.name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(fmt::amount(hide, &a.kind, a.balance)).strong());
                            if a.kind == "btc" {
                                if let Some(p) = price {
                                    ui.label(RichText::new(fmt::brl_f(hide, a.balance as f64 / 1e8 * p)).small().color(DIM));
                                }
                            }
                        });
                    });
                }
                if d.accounts.is_empty() {
                    ui.label(RichText::new("nenhuma conta ainda").color(DIM));
                }
            });
            card().show(&mut c[1], |ui| {
                ui.set_min_width(ui.available_width());
                widgets::section(ui, &format!("Este mês · {}", fmt::month_long(&month)), "");
                ui.add_space(4.0);
                widgets::kv(ui, "Receitas", &fmt::brl(hide, income), GREEN);
                widgets::kv(ui, "Despesas", &fmt::brl(hide, expense), RED);
                let net = income - expense;
                widgets::kv(ui, "Sobra", &fmt::brl(hide, net), if net >= 0 { GREEN } else { RED });
                if let Some(p) = price.filter(|p| *p > 0.0) {
                    widgets::kv(ui, "Despesas em sats", &fmt::sats(hide, (expense as f64 / 100.0 / p * 1e8).round() as i64), ACCENT);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let txt = if pending_n == 0 {
                        RichText::new("✓ despesas fixas do mês pagas").color(GREEN)
                    } else {
                        RichText::new(format!("{pending_n} despesa(s) fixa(s) pendente(s)")).color(WARM)
                    };
                    ui.label(txt);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("ver fixas ›").clicked() {
                            act = Some(Act::Goto(Page::Fixed));
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Mercado:").color(MUTED));
                    ui.label(RichText::new(&verdict.0).color(verdict.1).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("indicadores ›").clicked() {
                            act = Some(Act::Indicators);
                        }
                    });
                });
            });
        });

        ui.add_space(4.0);
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Últimas transações").size(16.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("ver todas ›").clicked() {
                        act = Some(Act::Goto(Page::Transactions));
                    }
                });
            });
            ui.add_space(4.0);
            if d.txs.is_empty() {
                ui.label(RichText::new("nenhuma transação — use os botões acima para lançar").color(DIM));
            }
            egui::Grid::new("recent").num_columns(5).striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
                for tx in d.txs.iter().take(8) {
                    ui.label(RichText::new(fmt::date_br(&tx.date)).color(MUTED));
                    let r = ui.add(egui::Label::new(&tx.description).sense(egui::Sense::click()));
                    if r.on_hover_text("clique para editar").clicked() {
                        act = Some(Act::Edit(tx.clone()));
                    }
                    ui.label(RichText::new(&tx.category).color(DIM));
                    ui.label(RichText::new(&tx.account).color(DIM));
                    let col = if tx.excluded { MUTED } else if tx.amount < 0 { RED } else { GREEN };
                    ui.label(RichText::new(fmt::amount(hide, &tx.kind, tx.amount)).color(col).strong());
                    ui.end_row();
                }
            });
        });
    });

    match act {
        Some(Act::Tx(k)) => app.dialog = dialogs::new_tx(app, k),
        Some(Act::Account) => {
            app.dialog = Dialog::Account { name: String::new(), btc: false, currency: "BRL".into(), err: None }
        }
        Some(Act::Goto(p)) => app.page = p,
        Some(Act::Indicators) => {
            app.page = Page::Reports;
            app.report_tab = ReportTab::Indicators;
        }
        Some(Act::Edit(tx)) => app.dialog = dialogs::edit_tx(app, &tx),
        None => {}
    }
}
