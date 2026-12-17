use crate::db;
use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Cell, Paragraph, Row, Table, TableState,
};
use ratatui::Frame;

pub(super) fn draw_profiles(f: &mut Frame, app: &mut App, area: Rect) {
    let visible = area.height.saturating_sub(4) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }
    let price = app.price;

    if let Some(pid) = app.profile_open {
        let pname = app
            .profiles
            .iter()
            .find(|p| p.id == pid)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let (qty, cost, avg_cpb) = profile_summary(&app.prof_lines);
        let avg_brl = avg_cpb / 100.0;
        let mut sum_lines: Vec<Line> = vec![Line::from(vec![
            Span::styled("Sats  ", Style::default().fg(MUTED)),
            Span::styled(
                fmt_int(qty),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::raw("     "),
            Span::styled("Custo  ", Style::default().fg(MUTED)),
            Span::styled(
                db::fmt_brl(cost),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::raw("     "),
            Span::styled("Média  ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{}/BTC", db::fmt_brl(avg_cpb.round() as i64)),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
        ])];
        if let Some(pr) = price {
            let pct = if avg_brl > 0.0 {
                (pr / avg_brl - 1.0) * 100.0
            } else {
                0.0
            };
            let value_brl = qty as f64 / 1e8 * pr;
            let result = value_brl - cost as f64 / 100.0;
            let color = if pct >= 0.0 { GREEN } else { RED };
            sum_lines.push(Line::from(vec![
                Span::styled("Atual  ", Style::default().fg(MUTED)),
                Span::styled(
                    format!("{}/BTC", db::fmt_brl((pr * 100.0).round() as i64)),
                    Style::default().fg(TEXT),
                ),
                Span::raw("     "),
                Span::styled("Resultado  ", Style::default().fg(MUTED)),
                Span::styled(
                    format!("{pct:+.1}%  (R$ {result:+.2})"),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
            ]));
        } else {
            sum_lines.push(Line::from(Span::styled(
                "sem preço do BTC — use: satofre price AAAA-MM-DD valor",
                Style::default().fg(DIM),
            )));
        }
        let chunks = Layout::vertical([Constraint::Length(4), Constraint::Min(3)]).split(area);
        let head_block = panel_block(&format!("Preço Médio › {pname}"));
        let head_inner = head_block.inner(chunks[0]);
        f.render_widget(head_block, chunks[0]);
        f.render_widget(Paragraph::new(sum_lines), head_inner);

        if app.prof_lines.is_empty() {
            let p = Paragraph::new(Span::styled(
                "Sem linhas — tecle a para adicionar uma compra, venda ou posição inicial.",
                Style::default().fg(MUTED),
            ))
            .block(panel_block("linhas"));
            f.render_widget(p, chunks[1]);
            return;
        }
        let rows: Vec<Row> = app
            .prof_lines
            .iter()
            .map(|l| {
                Row::new(vec![
                    Cell::from(Span::styled(l.date.clone(), Style::default().fg(MUTED))),
                    Cell::from(Span::styled(line_kind_label(&l.kind), Style::default().fg(MUTED))),
                    cell_r(fmt_int(l.quantity), Style::default().fg(ACCENT)),
                    cell_r(db::fmt_brl(l.amount), Style::default().fg(TEXT)),
                    Cell::from(Span::styled(l.comment.clone(), Style::default().fg(MUTED))),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Length(11),
                Constraint::Length(15),
                Constraint::Length(12),
                Constraint::Length(14),
                Constraint::Min(16),
            ],
        )
        .header(hdr(&[
            ("Data", false),
            ("Tipo", false),
            ("Sats", true),
            ("Valor (R$)", true),
            ("Comentário", false),
        ]))
        .block(panel_block(&format!("linhas ({})", app.prof_lines.len())))
        .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
        app.list_area = Some(chunks[1]);
        let sel = if app.prof_lines.is_empty() { None } else { Some(app.sel) };
        let mut st = TableState::default().with_selected(sel);
        *st.offset_mut() = app.offset;
        f.render_stateful_widget(table, chunks[1], &mut st);
        return;
    }

    if app.profiles.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhum perfil — tecle a para criar (ex.: Bitcoin) e cadastrar suas compras.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block("Preço Médio"));
        f.render_widget(p, area);
        return;
    }
    let mut rows = Vec::new();
    for p in &app.profiles {
        let lines = db::profile_lines(app.conn, p.id).unwrap_or_default();
        let (qty, cost, avg_cpb) = profile_summary(&lines);
        let avg_brl = avg_cpb / 100.0;
        let (atual, res, color) = match price {
            Some(pr) if avg_brl > 0.0 => {
                let pct = (pr / avg_brl - 1.0) * 100.0;
                (
                    db::fmt_brl((pr * 100.0).round() as i64),
                    format!("{pct:+.1}%"),
                    if pct >= 0.0 { GREEN } else { RED },
                )
            }
            _ => ("—".to_string(), "—".to_string(), DIM),
        };
        rows.push(Row::new(vec![
            Cell::from(Span::styled(
                p.name.clone(),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            )),
            cell_r(fmt_int(qty), Style::default().fg(ACCENT)),
            cell_r(db::fmt_brl(cost), Style::default().fg(TEXT)),
            cell_r(db::fmt_brl(avg_cpb.round() as i64), Style::default().fg(MUTED)),
            cell_r(atual, Style::default().fg(MUTED)),
            cell_r(res, Style::default().fg(color).add_modifier(Modifier::BOLD)),
        ]));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Min(16),
            Constraint::Length(12),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(10),
        ],
    )
    .header(hdr(&[
        ("Perfil", false),
        ("Sats", true),
        ("Custo", true),
        ("Média", true),
        ("Atual", true),
        ("Resultado", true),
    ]))
    .block(panel_block(&format!("Preço Médio · {}", app.profiles.len())))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
    app.list_area = Some(area);
    let sel = if app.profiles.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

