//! Relatórios: Resumo, Patrimônio, Fluxo, Sats, Categorias e Indicadores.

use egui::{Color32, RichText, Ui};
use egui_plot::{Bar, BarChart, Legend, Line, Plot, PlotPoints};

use crate::app::{MonthData, ReportTab, SatofreApp};
use crate::theme::*;
use crate::{fmt, widgets};

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let narrow = ui.available_width() < 900.0;
    let show_month = app.report_tab != ReportTab::Indicators;
    ui.horizontal(|ui| {
        let labels: Vec<&str> = ReportTab::ALL.iter().map(|t| t.label()).collect();
        let cur = ReportTab::ALL.iter().position(|t| *t == app.report_tab).unwrap_or(0);
        if let Some(i) = widgets::tabs(ui, &labels, cur) {
            app.report_tab = ReportTab::ALL[i];
        }
        if show_month && !narrow {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut m = app.month.clone();
                if widgets::month_picker(ui, &mut m) {
                    app.month = m;
                }
            });
        }
    });
    if show_month && narrow {
        let mut m = app.month.clone();
        if widgets::month_picker(ui, &mut m) {
            app.month = m;
        }
    }
    ui.add_space(6.0);
    if app.report_tab == ReportTab::Indicators {
        super::indicators::ui(app, ui);
        return;
    }
    let hide = app.hide;
    let tab = app.report_tab;
    let wealth_months = app.wealth_months;
    let mut new_wm = None;
    let mut goto_ind = false;
    app.ensure_month();
    let Some(m) = app.month_ref() else { return };
    let Some(d) = &app.data else { return };

    widgets::page_scroll(ui, "page", |ui| match tab {
        ReportTab::Summary => summary(ui, d, m, hide, &mut goto_ind),
        ReportTab::Wealth => wealth(ui, m, hide, wealth_months, &mut new_wm),
        ReportTab::Flow => flow(ui, m, hide),
        ReportTab::Sats => sats(ui, m, hide),
        ReportTab::Categories => categories(ui, m, hide),
        ReportTab::Indicators => {}
    });
    if let Some(w) = new_wm {
        app.wealth_months = w;
    }
    if goto_ind {
        app.report_tab = ReportTab::Indicators;
    }
}

fn summary(ui: &mut Ui, d: &crate::app::Data, m: &MonthData, hide: bool, goto_ind: &mut bool) {
    let t = &d.totals;
    ui.columns(3, |c| {
        card().show(&mut c[0], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Patrimônio", "");
            ui.label(RichText::new(fmt::brl(hide, t.total_brl_cents)).size(26.0).strong());
            widgets::kv(ui, "em sats", &fmt::sats(hide, t.total_sats), ACCENT);
            if let Some(u) = d.fx_usd.filter(|r| *r > 0.0) {
                widgets::kv(ui, "em dólar", &if hide { "••••••".into() } else { fmt::usd(t.total_brl_cents as f64 / 100.0 / u) }, TEXT);
            }
            widgets::kv(ui, "contas", &fmt::brl(hide, t.fiat_cents), MUTED);
            widgets::kv(ui, "ativos", &fmt::brl(hide, t.assets_cents), MUTED);
        });
        card().show(&mut c[1], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Sua máxima histórica", "");
            match &m.ath {
                Some(a) => {
                    ui.label(RichText::new(fmt::brl(hide, a.ath_cents)).size(26.0).strong());
                    widgets::kv(ui, "em", &fmt::date_br(&a.ath_date), MUTED);
                    widgets::kv(ui, "distância do topo", &fmt::pct(a.decline_pct), if a.decline_pct < -0.5 { RED } else { GREEN });
                    widgets::kv(ui, "maior queda", &fmt::pct(a.max_drawdown_pct), MUTED);
                    if let Some(p) = a.btc_price_to_ath {
                        widgets::kv(ui, "BTC para voltar ao topo", &fmt::price_brl(p), ACCENT);
                    }
                }
                None => {
                    ui.label(RichText::new("sem histórico ainda").color(DIM));
                }
            }
        });
        card().show(&mut c[2], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Seu stack", "");
            let supply = 21_000_000i64 * 100_000_000;
            ui.label(RichText::new(fmt::sats(hide, t.btc_sats)).size(26.0).strong().color(ACCENT));
            widgets::kv(ui, "do supply total", &format!("{:.8}%", t.btc_sats as f64 / supply as f64 * 100.0).replace('.', ","), MUTED);
            widgets::kv(ui, "pessoas poderiam ter o mesmo", &fmt::int((supply / t.btc_sats.max(1)).max(1)), MUTED);
            if let Some(a) = &m.ath {
                widgets::kv(ui, "maior stack", &fmt::sats(hide, a.max_stack), MUTED);
            }
        });
    });
    ui.add_space(4.0);
    ui.columns(3, |c| {
        card().show(&mut c[0], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Taxa de queima do mês", "");
            if let Some(b) = &m.burn {
                ui.label(RichText::new(fmt::brl(hide, b.spent_cents)).size(24.0).strong().color(RED));
                widgets::kv(ui, "média por dia", &fmt::brl(hide, b.avg_daily_cents), MUTED);
                widgets::kv(
                    ui,
                    "projeção do mês",
                    &b.projected_cents.map(|p| fmt::brl(hide, p)).unwrap_or("a partir do dia 5".into()),
                    TEXT,
                );
                widgets::kv(ui, "mediana 12 meses", &fmt::brl(hide, b.median_cents), MUTED);
                if let Some(v) = b.vs_median_pct {
                    widgets::kv(ui, "vs mediana", &fmt::pct(v), if v > 0.0 { RED } else { GREEN });
                }
                let frac = (b.days_elapsed as f32 / b.days_in_month.max(1) as f32).clamp(0.0, 1.0);
                ui.add(egui::ProgressBar::new(frac).text(format!("dia {} de {}", b.days_elapsed, b.days_in_month)).fill(ACCENT_DIM));
            }
        });
        card().show(&mut c[1], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Estatísticas", "");
            if let Some(s) = &m.stats {
                widgets::kv(ui, "gasto mediano/mês (12m)", &fmt::brl(hide, s.median_expenses_cents), TEXT);
                if let Some(y) = s.yoy_pct {
                    widgets::kv(ui, "vs ano anterior", &fmt::pct(y), if y > 0.0 { RED } else { GREEN });
                }
                if let Some(ms) = s.median_sats {
                    widgets::kv(ui, "gasto mediano em sats", &fmt::sats(hide, ms), ACCENT);
                }
                widgets::kv(ui, "meses cobertos pelo patrimônio", &fmt::dec(s.coverage_months, 1), GREEN);
            }
        });
        card().show(&mut c[2], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Mercado BTC", "");
            let v = super::indicators::verdict(&d.indicators);
            ui.label(RichText::new(&v.0).size(18.0).strong().color(v.1));
            for ind in d.indicators.iter().filter(|i| i.available).take(4) {
                widgets::kv(ui, &super::indicators::display_name(ind.name), &format!("{} · {}", ind.value.replace('.', ","), ind.zone), widgets::zone_color(&ind.zone));
            }
            if ui.small_button("ver indicadores ›").clicked() {
                *goto_ind = true;
            }
        });
    });
    ui.add_space(4.0);
    card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        widgets::section(ui, "Preços simulados", "quanto valeria seu patrimônio com o BTC em outro preço");
        if let Some(p) = t.price {
            ui.columns(5, |c| {
                for (i, f) in [0.5, 0.75, 1.5, 2.0, 5.0].iter().enumerate() {
                    let sim = p * f;
                    let total = t.fiat_cents + t.assets_cents + (t.btc_sats as f64 / 1e8 * sim * 100.0).round() as i64;
                    c[i].label(RichText::new(format!("BTC {}", fmt::axis_brl(sim))).color(MUTED));
                    c[i].label(RichText::new(fmt::brl(hide, total)).strong().color(if *f >= 1.0 { GREEN } else { RED }));
                }
            });
        }
    });
}

fn wealth(ui: &mut Ui, m: &MonthData, hide: bool, months: usize, new_wm: &mut Option<usize>) {
    let n = months.min(m.series.len());
    let mut series = &m.series[m.series.len() - n..];
    // corta os meses antes do primeiro lançamento (patrimônio zerado)
    while series.len() > 2 && series[0].value_cents <= 0 && series[0].btc_sats <= 0 {
        series = &series[1..];
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Período:").color(MUTED));
        for (v, l) in [(6, "6 meses"), (12, "1 ano"), (24, "2 anos"), (60, "5 anos")] {
            if ui.selectable_label(months == v, l).clicked() {
                *new_wm = Some(v);
            }
        }
    });
    let known: Vec<(usize, &satofre::report::MonthRow)> = series.iter().enumerate().filter(|(_, r)| r.value_cents >= 0).collect();
    if known.len() < 2 {
        widgets::empty(ui, "◔", "Pouco histórico ainda", "O gráfico aparece quando houver pelo menos 2 meses com lançamentos e preço do BTC.");
        return;
    }
    let first = known[0].1.value_cents;
    let last = known[known.len() - 1].1.value_cents;
    let max = known.iter().map(|x| x.1.value_cents).max().unwrap_or(0);
    let min = known.iter().map(|x| x.1.value_cents).min().unwrap_or(0);
    ui.columns(4, |c| {
        widgets::stat(&mut c[0], "Atual", &fmt::brl(hide, last), "", TEXT);
        let pct = if first > 0 { (last as f64 / first as f64 - 1.0) * 100.0 } else { 0.0 };
        widgets::stat(&mut c[1], "Variação no período", &fmt::pct(pct), "", if pct >= 0.0 { GREEN } else { RED });
        widgets::stat(&mut c[2], "Máximo", &fmt::brl(hide, max), "", MUTED);
        widgets::stat(&mut c[3], "Mínimo", &fmt::brl(hide, min), "", MUTED);
    });
    let labels: Vec<String> = series.iter().map(|r| fmt::month_short(&r.month)).collect();
    let brl: Vec<[f64; 2]> = known.iter().map(|(i, r)| [*i as f64, r.value_cents as f64 / 100.0]).collect();
    let sats: Vec<[f64; 2]> = known.iter().filter(|(_, r)| r.btc_sats >= 0).map(|(i, r)| [*i as f64, r.btc_sats as f64]).collect();
    card().show(ui, |ui| {
        widgets::section(ui, "Patrimônio total (R$)", "passe o mouse para ver os valores · roda do mouse dá zoom");
        let l2 = labels.clone();
        Plot::new("wealth")
            .height(300.0)
            .allow_scroll(false)
            .x_axis_formatter(move |g, _| l2.get(g.value.round() as usize).cloned().unwrap_or_default())
            .y_axis_formatter(move |g, _| if hide { "••".into() } else { fmt::axis_brl(g.value) })
            .label_formatter({
                let labels = labels.clone();
                move |pos| match pos {
                    egui_plot::HoverPosition::NearDataPoint { position, .. } => Some(format!(
                        "{}\n{}",
                        labels.get(position.x.round() as usize).cloned().unwrap_or_default(),
                        if hide { "••••".into() } else { fmt::brl_f(false, position.y) }
                    )),
                    _ => None,
                }
            })
            .show(ui, |p| {
                p.line(Line::new("Patrimônio", PlotPoints::from(brl)).color(ACCENT).width(2.5).fill(0.0).fill_alpha(0.08));
            });
    });
    if !sats.is_empty() {
        card().show(ui, |ui| {
            widgets::section(ui, "Bitcoin (sats)", "");
            let l2 = labels.clone();
            Plot::new("wealth_sats")
                .height(180.0)
                .allow_scroll(false)
                .x_axis_formatter(move |g, _| l2.get(g.value.round() as usize).cloned().unwrap_or_default())
                .y_axis_formatter(move |g, _| if hide { "••".into() } else { fmt::int(g.value as i64) })
                .show(ui, |p| {
                    p.line(Line::new("sats", PlotPoints::from(sats)).color(BLUE).width(2.0));
                });
        });
    }
}

fn bars(name: &str, vals: &[(f64, f64)], color: Color32, offset: f64, width: f64) -> BarChart {
    BarChart::new(name, vals.iter().map(|(x, y)| Bar::new(*x + offset, *y).width(width)).collect()).color(color)
}

fn flow(ui: &mut Ui, m: &MonthData, hide: bool) {
    let labels: Vec<String> = m.totals.iter().map(|t| fmt::month_short(&t.month)).collect();
    let inc: Vec<(f64, f64)> = m.totals.iter().enumerate().map(|(i, t)| (i as f64, t.income_cents as f64 / 100.0)).collect();
    let exp: Vec<(f64, f64)> = m.totals.iter().enumerate().map(|(i, t)| (i as f64, t.expense_cents as f64 / 100.0)).collect();
    ui.columns(2, |c| {
        card().show(&mut c[0], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Taxa de queima", "");
            if let Some(b) = &m.burn {
                widgets::kv(ui, "gasto até agora", &fmt::brl(hide, b.spent_cents), RED);
                widgets::kv(ui, "média diária", &fmt::brl(hide, b.avg_daily_cents), TEXT);
                widgets::kv(ui, "projeção", &b.projected_cents.map(|p| fmt::brl(hide, p)).unwrap_or("a partir do dia 5".into()), TEXT);
                widgets::kv(ui, "mediana 12m", &fmt::brl(hide, b.median_cents), MUTED);
            }
        });
        card().show(&mut c[1], |ui| {
            ui.set_min_width(ui.available_width());
            widgets::section(ui, "Fixas vs variáveis", "");
            if let Some(f) = &m.fvv {
                let tot = (f.fixed_cents + f.variable_cents).max(1) as f32;
                widgets::kv(ui, "fixas", &fmt::brl(hide, f.fixed_cents), BLUE);
                widgets::kv(ui, "variáveis", &fmt::brl(hide, f.variable_cents), WARM);
                ui.add(egui::ProgressBar::new(f.fixed_cents as f32 / tot).text(format!("{:.0}% fixas", f.fixed_cents as f32 / tot * 100.0)).fill(BLUE.gamma_multiply(0.6)));
            }
        });
    });
    card().show(ui, |ui| {
        widgets::section(ui, "Receitas e despesas · 12 meses", "verde receitas · vermelho despesas");
        let l2 = labels.clone();
        Plot::new("flow")
            .height(260.0)
            .allow_scroll(false)
            .legend(Legend::default())
            .x_axis_formatter(move |g, _| l2.get(g.value.round() as usize).cloned().unwrap_or_default())
            .y_axis_formatter(move |g, _| if hide { "••".into() } else { fmt::axis_brl(g.value) })
            .show(ui, |p| {
                p.bar_chart(bars("Receitas", &inc, GREEN, -0.18, 0.34));
                p.bar_chart(bars("Despesas", &exp, RED, 0.18, 0.34));
            });
    });
    card().show(ui, |ui| {
        widgets::section(ui, "Totais mensais", "");
        egui::Grid::new("totals").num_columns(7).striped(true).spacing([22.0, 5.0]).show(ui, |ui| {
            for h in ["Mês", "Patrimônio", "vs mês ant.", "Receitas", "Despesas", "BTC comprado", "BTC vendido"] {
                ui.label(RichText::new(h).small().strong().color(MUTED));
            }
            ui.end_row();
            for t in m.totals.iter().rev() {
                ui.label(fmt::month_short(&t.month));
                ui.label(if t.total_cents >= 0 { fmt::brl(hide, t.total_cents) } else { "—".into() });
                match t.pct_prev_month {
                    Some(p) => ui.label(RichText::new(fmt::pct(p)).color(if p >= 0.0 { GREEN } else { RED })),
                    None => ui.label(RichText::new("—").color(DIM)),
                };
                ui.label(RichText::new(fmt::brl(hide, t.income_cents)).color(GREEN));
                ui.label(RichText::new(fmt::brl(hide, t.expense_cents)).color(RED));
                ui.label(RichText::new(fmt::sats(hide, t.btc_bought_sats)).color(ACCENT));
                ui.label(RichText::new(fmt::sats(hide, t.btc_sold_sats)).color(MUTED));
                ui.end_row();
            }
        });
    });
}

fn sats(ui: &mut Ui, m: &MonthData, hide: bool) {
    let labels: Vec<String> = m.sats.iter().map(|s| fmt::month_short(&s.month)).collect();
    let earned: Vec<(f64, f64)> = m.sats.iter().enumerate().map(|(i, s)| (i as f64, s.earned_sats as f64)).collect();
    let spent: Vec<(f64, f64)> = m.sats.iter().enumerate().map(|(i, s)| (i as f64, -(s.spent_sats as f64))).collect();
    let vel: Vec<[f64; 2]> = m.sats.iter().enumerate().map(|(i, s)| [i as f64, s.velocity_sats as f64]).collect();
    let total_vel: i64 = m.sats.iter().map(|s| s.velocity_sats).sum();
    ui.columns(3, |c| {
        widgets::stat(&mut c[0], "Ganhos (12m)", &fmt::sats(hide, m.sats.iter().map(|s| s.earned_sats).sum()), "receitas convertidas em sats", GREEN);
        widgets::stat(&mut c[1], "Gastos (12m)", &fmt::sats(hide, m.sats.iter().map(|s| s.spent_sats).sum()), "despesas convertidas em sats", RED);
        widgets::stat(&mut c[2], "Velocidade do stack (12m)", &fmt::sats(hide, total_vel), "ganhos − gastos + compras − vendas", if total_vel >= 0 { GREEN } else { RED });
    });
    card().show(ui, |ui| {
        widgets::section(ui, "Sats ganhos e gastos por mês", "linha laranja = velocidade do stack");
        let l2 = labels.clone();
        Plot::new("sats")
            .height(300.0)
            .allow_scroll(false)
            .legend(Legend::default())
            .x_axis_formatter(move |g, _| l2.get(g.value.round() as usize).cloned().unwrap_or_default())
            .y_axis_formatter(move |g, _| if hide { "••".into() } else { fmt::int(g.value as i64) })
            .show(ui, |p| {
                p.bar_chart(bars("Ganhos", &earned, GREEN, 0.0, 0.6));
                p.bar_chart(bars("Gastos", &spent, RED, 0.0, 0.6));
                p.line(Line::new("Velocidade", PlotPoints::from(vel)).color(ACCENT).width(2.5));
            });
    });
    card().show(ui, |ui| {
        egui::Grid::new("satsgrid").num_columns(6).striped(true).spacing([28.0, 5.0]).show(ui, |ui| {
            for h in ["Mês", "Ganhos", "Gastos", "Compras", "Vendas", "Velocidade"] {
                ui.label(RichText::new(h).small().strong().color(MUTED));
            }
            ui.end_row();
            for s in m.sats.iter().rev() {
                ui.label(fmt::month_short(&s.month));
                ui.label(RichText::new(fmt::sats(hide, s.earned_sats)).color(GREEN));
                ui.label(RichText::new(fmt::sats(hide, s.spent_sats)).color(RED));
                ui.label(RichText::new(fmt::sats(hide, s.bought_sats)).color(ACCENT));
                ui.label(RichText::new(fmt::sats(hide, s.sold_sats)).color(MUTED));
                ui.label(RichText::new(fmt::sats(hide, s.velocity_sats)).strong().color(if s.velocity_sats >= 0 { GREEN } else { RED }));
                ui.end_row();
            }
        });
    });
}

fn category_bars(ui: &mut Ui, title: &str, items: &[(String, i64)], color: Color32, hide: bool) {
    card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let total: i64 = items.iter().map(|x| x.1).sum();
        widgets::section(ui, title, &fmt::brl(hide, total));
        if items.is_empty() {
            ui.label(RichText::new("nada neste mês").color(DIM));
            return;
        }
        let max = items.iter().map(|x| x.1).max().unwrap_or(1).max(1);
        for (name, v) in items {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(130.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(130.0);
                    ui.add(egui::Label::new(RichText::new(if name.is_empty() { "(sem categoria)" } else { name }).color(MUTED)).truncate());
                });
                let w = (ui.available_width() - 190.0).max(40.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 14.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 4, PANEL_HI);
                let mut r = rect;
                r.set_width(rect.width() * (*v as f32 / max as f32));
                ui.painter().rect_filled(r, 4, color);
                ui.label(RichText::new(fmt::brl(hide, *v)).strong());
                ui.label(RichText::new(format!("{:.0}%", *v as f64 / total.max(1) as f64 * 100.0)).small().color(DIM));
            });
        }
    });
}

fn categories(ui: &mut Ui, m: &MonthData, hide: bool) {
    let Some(r) = &m.report else { return };
    ui.columns(2, |c| {
        category_bars(&mut c[0], "Despesas por categoria", &r.by_category, RED.gamma_multiply(0.8), hide);
        category_bars(&mut c[1], "Receitas por categoria", &r.income_by_category, GREEN.gamma_multiply(0.8), hide);
    });
}
