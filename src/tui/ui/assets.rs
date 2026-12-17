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

pub(super) fn draw_assets(f: &mut Frame, app: &mut App, area: Rect) {
    app.list_area = Some(area);
    let visible = area.height.saturating_sub(4) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }
    let mut totals: Vec<(String, f64)> = Vec::new();
    for a in &app.assets {
        let v = a.quantity * a.price;
        if let Some(t) = totals.iter_mut().find(|(c, _)| *c == a.currency) {
            t.1 += v;
        } else {
            totals.push((a.currency.clone(), v));
        }
    }
    let tot_txt = totals
        .iter()
        .map(|(c, v)| format!("{c} {v:.2}"))
        .collect::<Vec<_>>()
        .join(" · ");
    let title = if tot_txt.is_empty() {
        "Ativos".to_string()
    } else {
        format!("Ativos · {tot_txt}")
    };
    if app.assets.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhum ativo — tecle a para adicionar (ações, cripto, ETF...).",
            Style::default().fg(MUTED),
        ))
        .block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }
    let rows: Vec<Row> = app
        .assets
        .iter()
        .map(|a| {
            let muted = Style::default().fg(MUTED);
            Row::new(vec![
                Cell::from(Span::styled(a.name.clone(), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))),
                Cell::from(Span::styled(a.kind.clone(), muted)),
                cell_r(trim_float(a.quantity), muted),
                cell_r(format!("{} {:.2}", a.currency, a.price), muted),
                cell_r(
                    format!("{} {:.2}", a.currency, a.quantity * a.price),
                    Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
                ),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Min(14),
            Constraint::Length(11),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(16),
        ],
    )
    .header(hdr(&[
        ("Ativo", false),
        ("Tipo", false),
        ("Qtd", true),
        ("Preço", true),
        ("Valor", true),
    ]))
    .block(panel_block(&title))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
    let (div_brl, div_sats) = report::daily_dividend(app.conn);
    let chunks = if div_brl > 0.0 {
        Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).split(area)
    } else {
        Layout::vertical([Constraint::Min(3), Constraint::Length(0)]).split(area)
    };
    let sel = if app.assets.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, chunks[0], &mut st);
    if div_brl > 0.0 {
        let mut spans = vec![
            Span::styled("Dividendos estimados  ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{} / dia", v_brl(false, (div_brl * 100.0).round() as i64)),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            ),
        ];
        if let Some(sats) = div_sats {
            let daily = sats.round() as i64;
            spans.push(Span::styled("  ≈  ", Style::default().fg(DIM)));
            spans.push(Span::styled(
                format!("{} sats / dia", fmt_int(daily)),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(
                    "   (≈ {} sats/mês · {} /mês)",
                    fmt_int(daily * 30),
                    v_brl(false, (div_brl * 100.0 * 30.0).round() as i64)
                ),
                Style::default().fg(MUTED),
            ));
        } else {
            spans.push(Span::styled(
                "   (defina o preço do BTC para ver em sats)",
                Style::default().fg(DIM),
            ));
        }
        let p = Paragraph::new(Line::from(spans)).block(panel_block("renda estimada"));
        f.render_widget(p, chunks[1]);
    }
}

