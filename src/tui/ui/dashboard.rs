use crate::db;
use crate::report;
use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Cell, Paragraph, Row, Table, TableState,
};
use ratatui::Frame;
use super::charts::draw_wealth_chart;

pub(super) fn draw_dashboard(f: &mut Frame, app: &mut App, area: Rect) {
    let hide = app.hide_values;
    let (total_cents, total_sats) = app.totals();
    let t = report::totals_now(app.conn);
    let rows_l = Layout::vertical([Constraint::Length(5), Constraint::Min(3)]).split(area);

    let mut hero: Vec<Line> = Vec::new();
    hero.push(Line::from(Span::styled("Patrimônio", Style::default().fg(MUTED))));
    hero.push(Line::from(vec![
        Span::styled(
            v_brl(hide, total_cents),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("   "),
        Span::styled(format!("≈ {} sats", v_int(hide, total_sats)), Style::default().fg(TEXT)),
    ]));
    let mut det = vec![
        Span::styled("contas ", Style::default().fg(DIM)),
        Span::styled(db::fmt_brl(t.fiat_cents), Style::default().fg(TEXT)),
        Span::styled("   ativos ", Style::default().fg(DIM)),
        Span::styled(db::fmt_brl(t.assets_cents), Style::default().fg(TEXT)),
    ];
    if let Some(p) = app.price {
        det.push(Span::styled("   BTC ", Style::default().fg(DIM)));
        det.push(Span::styled(
            db::fmt_brl((p * 100.0).round() as i64),
            Style::default().fg(TEXT),
        ));
    }
    hero.push(Line::from(det));
    let hero_block = panel_block("visão geral");
    let hero_inner = hero_block.inner(rows_l[0]);
    f.render_widget(hero_block, rows_l[0]);
    f.render_widget(Paragraph::new(hero), hero_inner);

    let cols = Layout::horizontal([Constraint::Percentage(48), Constraint::Percentage(52)]).split(rows_l[1]);
    app.list_area = Some(cols[0]);

    // contas
    if app.accounts.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhuma conta — tecle n para criar.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block("contas"));
        f.render_widget(p, cols[0]);
    } else {
        let visible = cols[0].height.saturating_sub(4) as usize;
        if app.sel < app.offset {
            app.offset = app.sel;
        }
        if visible > 1 && app.sel >= app.offset + visible - 1 {
            app.offset = app.sel + 2 - visible;
        }
        let rows: Vec<Row> = app
            .accounts
            .iter()
            .map(|a| {
                let (bal_style, cur) = if a.kind == "btc" {
                    (Style::default().fg(ACCENT), "BTC".to_string())
                } else {
                    (Style::default().fg(TEXT), a.currency.clone())
                };
                Row::new(vec![
                    Cell::from(Span::styled(a.name.clone(), Style::default().fg(TEXT))),
                    Cell::from(Span::styled(cur, Style::default().fg(DIM))),
                    cell_r(db::fmt_amount(&a.kind, a.balance), bal_style.add_modifier(Modifier::BOLD)),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Min(14),
                Constraint::Length(5),
                Constraint::Length(18),
            ],
        )
        .header(hdr(&[("Conta", false), ("Moeda", false), ("Saldo", true)]))
        .block(panel_block("contas"))
        .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
        let sel = if app.accounts.is_empty() { None } else { Some(app.sel) };
        let mut st = TableState::default().with_selected(sel);
        *st.offset_mut() = app.offset;
        f.render_stateful_widget(table, cols[0], &mut st);
    }

    // evolução (gráfico com eixos e rótulos) + últimos meses
    let end_month = Local::now().format("%Y-%m").to_string();
    let series = report::monthly_series(app.conn, &end_month, 12).unwrap_or_default();
    let known: Vec<&report::MonthRow> = series.iter().filter(|r| r.value_cents >= 0).collect();
    let mut title = "evolução · 12 meses (R$)".to_string();
    if known.len() >= 2 {
        let first = known[0].value_cents;
        let last = known[known.len() - 1].value_cents;
        if first > 0 {
            let pct = (last as f64 / first as f64 - 1.0) * 100.0;
            title.push_str(&format!(" · {pct:+.1}%"));
        }
    }
    if cols[1].height >= 20 {
        let rc = Layout::vertical([Constraint::Min(10), Constraint::Length(9)]).split(cols[1]);
        draw_wealth_chart(f, rc[0], &title, &series, hide);
        let last6: Vec<&report::MonthRow> = series.iter().rev().take(6).collect();
        let rows: Vec<Row> = last6
            .iter()
            .rev()
            .map(|r| {
                let v = if r.value_cents < 0 {
                    "—".to_string()
                } else {
                    v_brl(hide, r.value_cents)
                };
                let st = if r.btc_sats < 0 {
                    "—".to_string()
                } else {
                    fmt_int(r.btc_sats)
                };
                Row::new(vec![
                    Cell::from(Span::styled(r.month.clone(), Style::default().fg(MUTED))),
                    cell_r(v, Style::default().fg(TEXT)),
                    cell_r(st, Style::default().fg(ACCENT)),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Length(9),
                Constraint::Length(15),
                Constraint::Length(12),
            ],
        )
        .header(hdr(&[("Mês", false), ("Patrimônio (R$)", true), ("Sats", true)]))
        .block(panel_block("últimos 6 meses"));
        f.render_widget(table, rc[1]);
    } else {
        draw_wealth_chart(f, cols[1], &title, &series, hide);
    }
}

