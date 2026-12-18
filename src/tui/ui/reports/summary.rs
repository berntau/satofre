use crate::db;
use crate::report;
use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Color;
use ratatui::Frame;
use crate::tui::ui::charts::fmt_axis_reais;
use super::{draw_card, indicator_color};

pub(super) fn draw_reports_resumo(
    f: &mut Frame,
    app: &mut App,
    area: Rect,
    t: &report::Totals,
    price: f64,
    ath: &Option<report::AthInfo>,
    stats: &Option<report::Statistics>,
    sm: &report::StackMetrics,
) {
    let hide = app.hide_values;
    let fiat = t.fiat_cents;
    let assets = t.assets_cents;
    let sats = t.btc_sats;
    let btc_brl_cents = (sats as f64 / 1e8 * price * 100.0).round() as i64;
    let fx_usd = report::fx_rate(app.conn, "USD").filter(|r| *r > 0.0);
    let usd_fmt = |reais: f64| -> String {
        db::fmt_brl((reais * 100.0).round() as i64).replacen("R$", "US$", 1)
    };
    let total_usd = fx_usd.map(|r| t.total_brl_cents as f64 / 100.0 / r);
    let pct_btc = if t.total_brl_cents > 0 {
        btc_brl_cents as f64 / t.total_brl_cents as f64 * 100.0
    } else {
        0.0
    };

    // ---- Patrimônio
    let pat_rows: Vec<(String, String, Option<Color>)> = vec![
        (
            "Total (em BTC)".into(),
            format!("≈ {} sats", v_int(hide, t.total_sats)),
            Some(ACCENT),
        ),
        (
            "Total (em R$)".into(),
            v_brl(hide, t.total_brl_cents),
            Some(ACCENT),
        ),
        (
            "Total (em USD)".into(),
            total_usd
                .map(|v| if hide { "••••••".into() } else { usd_fmt(v) })
                .unwrap_or_else(|| "—".into()),
            None,
        ),
        (
            "BTC".into(),
            format!("{} sats", fmt_int(sats)),
            None,
        ),
        (
            "Preço do BTC".into(),
            db::fmt_brl((price * 100.0).round() as i64),
            None,
        ),
        ("Contas (fiat)".into(), db::fmt_brl(fiat), None),
        ("Ativos".into(), db::fmt_brl(assets), None),
        ("% em BTC".into(), format!("{:.1}%", pct_btc), None),
    ];
    let pat_title = "◈ Patrimônio".to_string();

    // ---- ATH
    let ath_rows: Vec<(String, String, Option<Color>)> = if let Some(a) = ath {
        let diff_color = if a.decline_pct >= 0.0 { GREEN } else { RED };
        vec![
            (
                "Máxima histórica".into(),
                db::fmt_brl(a.ath_cents),
                Some(ACCENT),
            ),
            ("Data".into(), a.ath_date.clone(), None),
            (
                "Diferença atual".into(),
                format!("{:+.1}%", a.decline_pct),
                Some(diff_color),
            ),
            (
                "Maior queda".into(),
                format!("{:.1}% em {}", a.max_drawdown_pct, a.max_drawdown_date),
                Some(RED),
            ),
            ("Dias submerso".into(), format!("{}", a.days_under_water), None),
            (
                "Preço BTC p/ ATH".into(),
                a.btc_price_to_ath
                    .map(|p| db::fmt_brl((p * 100.0).round() as i64))
                    .unwrap_or_else(|| "—".into()),
                None,
            ),
        ]
    } else {
        vec![("Máxima histórica".into(), "—".into(), Some(DIM))]
    };

    // ---- Stack
    let stack_rows: Vec<(String, String, Option<Color>)> = {
        let mut rows = vec![
            (
                "Stack atual".into(),
                format!("{} sats", fmt_int(sm.sats)),
                Some(ACCENT),
            ),
            (
                "% do supply".into(),
                format!("{:.8}%", sm.pct_supply),
                None,
            ),
            (
                "Ranking global".into(),
                format!("até {}", fmt_int(sm.people_same_stack)),
                None,
            ),
        ];
        if let Some(a) = ath {
            rows.push((
                "Stack máximo".into(),
                format!("{} sats", fmt_int(a.max_stack)),
                None,
            ));
            rows.push(("Data do máximo".into(), a.max_stack_date.clone(), None));
            let c = if a.stack_decline_pct >= 0.0 { GREEN } else { RED };
            rows.push((
                "Queda do máximo".into(),
                format!("{:+.1}%", a.stack_decline_pct),
                Some(c),
            ));
        }
        rows
    };

    // ---- Estatísticas
    let stats_rows: Vec<(String, String, Option<Color>)> = if let Some(st) = stats {
        vec![
            (
                "Mediana despesas (12m)".into(),
                db::fmt_brl(st.median_expenses_cents),
                None,
            ),
            (
                "Mediana em sats (12m)".into(),
                st.median_sats
                    .map(|v| format!("{} sats", fmt_int(v)))
                    .unwrap_or_else(|| "—".into()),
                None,
            ),
            (
                "Cobertura (meses)".into(),
                format!("{:.1}", st.coverage_months),
                None,
            ),
            (
                "Evolução YoY".into(),
                st.yoy_pct
                    .map(|y| format!("{y:+.1}%"))
                    .unwrap_or_else(|| "—".into()),
                st.yoy_pct.map(|y| if y >= 0.0 { RED } else { GREEN }),
            ),
        ]
    } else {
        vec![("Estatísticas".into(), "—".into(), Some(DIM))]
    };

    // ---- Burn rate
    let burn_rows: Vec<(String, String, Option<Color>)> =
        if let Ok(b) = report::burn_rate(app.conn, &app.report_month) {
            let proj = match b.projected_cents {
                Some(p) => db::fmt_brl(p),
                None => "a partir do dia 5".into(),
            };
            vec![
                (
                    "Gasto até agora".into(),
                    db::fmt_brl(b.spent_cents),
                    None,
                ),
                (
                    "Gasto médio diário".into(),
                    db::fmt_brl(b.avg_daily_cents),
                    None,
                ),
                ("Projeção fim do mês".into(), proj, None),
                (
                    "Mediana mensal (12m)".into(),
                    db::fmt_brl(b.median_cents),
                    None,
                ),
                (
                    "vs mediana".into(),
                    b.vs_median_pct
                        .map(|v| format!("{v:+.1}%"))
                        .unwrap_or_else(|| "—".into()),
                    b.vs_median_pct
                        .map(|v| if v >= 0.0 { RED } else { GREEN }),
                ),
            ]
        } else {
            vec![("Taxa de queima".into(), "—".into(), Some(DIM))]
        };

    // ---- Simulados
    let sim_rows: Vec<(String, String, Option<Color>)> = if price > 0.0 {
        [0.5f64, 0.75, 1.5, 2.0]
            .iter()
            .map(|f| {
                let sim_price = price * f;
                let total = fiat
                    + assets
                    + (sats as f64 / 1e8 * sim_price * 100.0).round() as i64;
                (
                    format!("{:.0}% · BTC {}", f * 100.0, fmt_axis_reais(sim_price)),
                    v_brl(hide, total),
                    None,
                )
            })
            .collect()
    } else {
        vec![("Preços simulados".into(), "—".into(), Some(DIM))]
    };

    // ---- Indicadores (resumo: 4 primeiros locais)
    let inds = report::indicators(app.conn);
    let mut ind_rows: Vec<(String, String, Option<Color>)> = Vec::new();
    for ind in inds.iter() {
        let val = if ind.available {
            format!("{} · {}", ind.value.replace('.', ","), ind.zone)
        } else {
            "—".to_string()
        };
        let col = if ind.available {
            Some(indicator_color(&ind.zone))
        } else {
            Some(DIM)
        };
        ind_rows.push((ind.name.to_string(), val, col));
    }

    let full = area.height >= 31;
    if full {
        let rows = Layout::vertical([
            Constraint::Length(24),
            Constraint::Length(1),
            Constraint::Min(6),
        ])
        .split(area);
        let cols =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(rows[0]);
        let left = Layout::vertical([
            Constraint::Length(9),
            Constraint::Length(1),
            Constraint::Length(7),
            Constraint::Length(1),
            Constraint::Length(6),
        ])
        .split(cols[0]);
        let right = Layout::vertical([
            Constraint::Length(8),
            Constraint::Length(1),
            Constraint::Length(8),
            Constraint::Length(1),
            Constraint::Length(6),
        ])
        .split(cols[1]);
        draw_card(f, left[0], &pat_title, &pat_rows);
        draw_card(f, right[0], "◔ Sua máxima histórica", &ath_rows);
        draw_card(
            f,
            left[2],
            &format!("Taxa de queima · {}", app.report_month),
            &burn_rows,
        );
        draw_card(f, right[2], "▤ Seu stack", &stack_rows);
        draw_card(f, left[4], "Preços simulados", &sim_rows);
        draw_card(f, right[4], "Estatísticas", &stats_rows);
        let ind_title = match crate::market::get(app.conn, "last_update") {
            Some(l) => format!(
                "Indicadores · mercado BTC · atualizado {} · detalhes na aba Indicadores",
                crate::market::ago(&l.fetched_at)
            ),
            None => "Indicadores · mercado BTC · tecle u para buscar online".to_string(),
        };
        draw_card(f, rows[2], &ind_title, &ind_rows);
    } else {
        // terminal baixo: grade compacta com os 6 cards principais
        let cols =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(area);
        let left = Layout::vertical([
            Constraint::Percentage(36),
            Constraint::Percentage(32),
            Constraint::Percentage(32),
        ])
        .split(cols[0]);
        let right = Layout::vertical([
            Constraint::Percentage(36),
            Constraint::Percentage(32),
            Constraint::Percentage(32),
        ])
        .split(cols[1]);
        draw_card(f, left[0], &pat_title, &pat_rows);
        draw_card(f, right[0], "◔ Sua máxima histórica", &ath_rows);
        draw_card(
            f,
            left[1],
            &format!("Taxa de queima · {}", app.report_month),
            &burn_rows,
        );
        draw_card(f, right[1], "▤ Seu stack", &stack_rows);
        draw_card(f, left[2], "Preços simulados", &sim_rows);
        draw_card(f, right[2], "Estatísticas", &stats_rows);
    }
}

