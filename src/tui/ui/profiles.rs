use crate::db;
use crate::tui::theme::*;
use crate::tui::*;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};
use ratatui::Frame;
use std::collections::HashMap;

use super::charts::fmt_axis_reais;

fn short_line_kind(k: &str) -> &'static str {
    match k {
        "sell" => "Venda",
        "setup" => "Inicial",
        _ => "Compra",
    }
}

fn compact_brl(cents: i64) -> String {
    if cents == 0 {
        "—".to_string()
    } else {
        fmt_axis_reais(cents as f64 / 100.0)
    }
}

fn draw_position_card(
    f: &mut Frame,
    area: Rect,
    title: &str,
    rows: &[(String, String, Option<Color>)],
) {
    if area.width < 12 || area.height < 3 {
        return;
    }
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let total_w = inner.width as usize;
    let label_w = (total_w / 2).clamp(6, 12);
    let mut lines: Vec<Line> = Vec::new();
    for (label, value, color) in rows.iter().take(inner.height as usize) {
        let lab = trunc(label, label_w);
        let max_val = total_w.saturating_sub(label_w + 1);
        let val = trunc(value, max_val.max(1));
        let gap = total_w.saturating_sub(lab.chars().count() + val.chars().count());
        lines.push(Line::from(vec![
            Span::styled(lab, Style::default().fg(MUTED)),
            Span::raw(" ".repeat(gap.max(1))),
            Span::styled(
                val,
                Style::default()
                    .fg(color.unwrap_or(TEXT))
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

const MONTHS: [&str; 12] = [
    "Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez",
];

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
        let lines_year = app.lines_in_profile_year();
        if !lines_year.is_empty() && app.sel >= lines_year.len() {
            app.sel = lines_year.len() - 1;
        }
        let (qty, cost, avg_cpb) = profile_summary(&app.prof_lines);
        let avg_brl = avg_cpb / 100.0;
        let year = app.profile_year;

        // ---------- barra de ferramentas do perfil (estilo Valt)
        let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).split(area);
        let mut left_spans: Vec<Span> = vec![
            Span::styled(" ₿ ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(
                pname.clone(),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::styled("   ano ", Style::default().fg(MUTED)),
            Span::styled(
                format!("‹ {year} ›"),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  [ ]", Style::default().fg(DIM)),
        ];
        let mut right_spans: Vec<Span> = Vec::new();
        if let Some(pr) = price {
            if avg_brl > 0.0 {
                let pct = (pr / avg_brl - 1.0) * 100.0;
                let color = if pct >= 0.0 { GREEN } else { RED };
                right_spans.push(Span::styled("Resultado ", Style::default().fg(DIM)));
                right_spans.push(Span::styled(
                    format!("{pct:+.1}%").replace('.', ","),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ));
                right_spans.push(Span::raw(" "));
            }
        }
        left_spans.push(Span::styled(
            format!("  · {} operações no ano", lines_year.len()),
            Style::default().fg(DIM),
        ));
        f.render_widget(Paragraph::new(Line::from(left_spans)), chunks[0]);
        if !right_spans.is_empty() {
            f.render_widget(
                Paragraph::new(Line::from(right_spans)).alignment(Alignment::Right),
                chunks[0],
            );
        }

        // ---------- corpo: tabela de operações (esq.) + resumo mensal/posição (dir.)
        let body = Layout::horizontal([Constraint::Percentage(67), Constraint::Percentage(33)])
            .split(chunks[1]);
        let left_chunks =
            Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(body[0]);
        let right_chunks =
            Layout::vertical([Constraint::Min(10), Constraint::Length(9)]).split(body[1]);

        // tabela de operações do ano selecionado
        let table_title = format!("operações · {} em {year}", lines_year.len());
        let mut line_running: HashMap<i64, (i64, i64)> = HashMap::new();
        {
            let mut rq = 0i64;
            let mut rc = 0i64;
            for l in &app.prof_lines {
                match l.kind.as_str() {
                    "sell" => {
                        if rq > 0 {
                            let avg = rc as f64 / rq as f64;
                            let q = l.quantity.min(rq);
                            rc -= (avg * q as f64).round() as i64;
                            rq -= q;
                        }
                    }
                    _ => {
                        rq += l.quantity;
                        rc += l.amount;
                    }
                }
                line_running.insert(l.id, (rq, rc));
            }
        }
        let mut sel_line: Option<db::ProfileLine> = None;
        if lines_year.is_empty() {
            let p = Paragraph::new(Span::styled(
                format!(
                    "Nenhuma operação em {year} — [ ] troca o ano; tecle a para adicionar."
                ),
                Style::default().fg(MUTED),
            ))
            .block(panel_block(&table_title));
            f.render_widget(p, left_chunks[0]);
        } else {
            if let Some(l) = lines_year.get(app.sel) {
                sel_line = Some(l.clone());
            }
            let rows: Vec<Row> = lines_year
                .iter()
                .map(|l| {
                    let unit_cents = if l.quantity > 0 {
                        (l.amount as f64 * 1e8 / l.quantity as f64).round() as i64
                    } else {
                        0
                    };
                    let kind_color = match l.kind.as_str() {
                        "sell" => RED,
                        "setup" => MUTED,
                        _ => GREEN,
                    };
                    Row::new(vec![
                        Cell::from(Span::styled(l.date.clone(), Style::default().fg(MUTED))),
                        Cell::from(Span::styled(
                            short_line_kind(&l.kind),
                            Style::default().fg(kind_color),
                        )),
                        cell_r(fmt_int(l.quantity), Style::default().fg(ACCENT)),
                        cell_r(
                            fmt_axis_reais(unit_cents as f64 / 100.0),
                            Style::default().fg(MUTED),
                        ),
                        cell_r(db::fmt_brl(l.amount), Style::default().fg(TEXT)),
                        Cell::from(Span::styled(
                            trunc(&l.comment, 22),
                            Style::default().fg(DIM),
                        )),
                    ])
                })
                .collect();
            let table = Table::new(
                rows,
                [
                    Constraint::Length(10),
                    Constraint::Length(7),
                    Constraint::Length(10),
                    Constraint::Length(9),
                    Constraint::Length(13),
                    Constraint::Min(8),
                ],
            )
            .header(hdr(&[
                ("Data", false),
                ("Tipo", false),
                ("Qtd (sats)", true),
                ("Preço/BTC", true),
                ("Valor", true),
                ("Coment.", false),
            ]))
            .block(panel_block(&table_title))
            .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
            app.list_area = Some(left_chunks[0]);
            let sel = Some(app.sel.min(lines_year.len() - 1));
            let mut st = TableState::default().with_selected(sel);
            *st.offset_mut() = app.offset;
            f.render_stateful_widget(table, left_chunks[0], &mut st);
        }
        // linha de detalhe da operação selecionada (Qtd Total / Custo Total / Custo Médio / preço exato)
        let detail = if let Some(l) = &sel_line {
            let unit_cents = if l.quantity > 0 {
                (l.amount as f64 * 1e8 / l.quantity as f64).round() as i64
            } else {
                0
            };
            let (tq, tc) = line_running.get(&l.id).copied().unwrap_or((0, 0));
            let avg_c = if tq > 0 {
                (tc as f64 * 1e8 / tq as f64).round() as i64
            } else {
                0
            };
            format!(
                " Qtd total {} sats · Custo total {} · Custo médio {}/BTC · Preço unit. {}/BTC",
                fmt_int(tq),
                db::fmt_brl(tc),
                db::fmt_brl(avg_c),
                db::fmt_brl(unit_cents)
            )
        } else {
            String::new()
        };
        f.render_widget(
            Paragraph::new(Span::styled(
                trunc(&detail, left_chunks[1].width as usize),
                Style::default().fg(DIM),
            )),
            left_chunks[1],
        );

        // resumo mensal do ano selecionado
        let mut bought = [0i64; 12];
        let mut sold = [0i64; 12];
        for l in &lines_year {
            let month = l
                .date
                .get(5..7)
                .and_then(|m| m.parse::<usize>().ok())
                .unwrap_or(0);
            if !(1..=12).contains(&month) {
                continue;
            }
            match l.kind.as_str() {
                "sell" => sold[month - 1] += l.amount,
                _ => bought[month - 1] += l.amount,
            }
        }
        let tot_b: i64 = bought.iter().sum();
        let tot_s: i64 = sold.iter().sum();
        let mut mrows: Vec<Row> = Vec::new();
        for i in 0..12 {
            let active = bought[i] != 0 || sold[i] != 0;
            let base = if active { MUTED } else { DIM };
            mrows.push(Row::new(vec![
                Cell::from(Span::styled(MONTHS[i], Style::default().fg(base))),
                cell_r(
                    compact_brl(bought[i]),
                    Style::default().fg(if bought[i] != 0 { GREEN } else { DIM }),
                ),
                cell_r(
                    compact_brl(sold[i]),
                    Style::default().fg(if sold[i] != 0 { RED } else { DIM }),
                ),
            ]));
        }
        mrows.push(Row::new(vec![
            Cell::from(Span::styled(
                "Total",
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            )),
            cell_r(
                compact_brl(tot_b),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            ),
            cell_r(
                compact_brl(tot_s),
                Style::default().fg(RED).add_modifier(Modifier::BOLD),
            ),
        ]));
        let mtable = Table::new(
            mrows,
            [
                Constraint::Length(5),
                Constraint::Length(10),
                Constraint::Length(10),
            ],
        )
        .header(hdr(&[("Mês", false), ("Compras", true), ("Vendas", true)]))
        .block(panel_block(&format!("Resumo mensal · {year}")));
        f.render_widget(mtable, right_chunks[0]);

        // card Posição atual
        let mut pos_rows: Vec<(String, String, Option<Color>)> = vec![
            (
                "Sats".into(),
                format!("{} sats", fmt_int(qty)),
                Some(ACCENT),
            ),
            ("Custo total".into(), db::fmt_brl(cost), None),
            (
                "Preço médio".into(),
                db::fmt_brl(avg_cpb.round() as i64),
                None,
            ),
        ];
        if let Some(pr) = price {
            let value_brl = qty as f64 / 1e8 * pr;
            let pct = if avg_brl > 0.0 {
                (pr / avg_brl - 1.0) * 100.0
            } else {
                0.0
            };
            let result_cents = (value_brl * 100.0).round() as i64 - cost;
            let color = if pct >= 0.0 { GREEN } else { RED };
            pos_rows.push((
                "Preço atual".into(),
                db::fmt_brl((pr * 100.0).round() as i64),
                None,
            ));
            pos_rows.push((
                "Valor atual".into(),
                db::fmt_brl((value_brl * 100.0).round() as i64),
                Some(ACCENT),
            ));
            pos_rows.push((
                "% resultado".into(),
                format!("{pct:+.1}%").replace('.', ","),
                Some(color),
            ));
            pos_rows.push(("R$ resultado".into(), db::fmt_brl(result_cents), Some(color)));
        } else {
            pos_rows.push(("Preço atual".into(), "—".into(), Some(DIM)));
        }
        draw_position_card(f, right_chunks[1], "Posição atual", &pos_rows);
        return;
    }

    // ---------- lista de perfis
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
                    format!("{pct:+.1}%").replace('.', ","),
                    if pct >= 0.0 { GREEN } else { RED },
                )
            }
            _ => ("—".to_string(), "—".to_string(), DIM),
        };
        rows.push(Row::new(vec![
            Cell::from(Span::styled(
                format!("₿ {}", p.name),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            )),
            cell_r(fmt_int(qty), Style::default().fg(ACCENT)),
            cell_r(db::fmt_brl(cost), Style::default().fg(TEXT)),
            cell_r(
                db::fmt_brl(avg_cpb.round() as i64),
                Style::default().fg(MUTED),
            ),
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
    .block(panel_block(&format!(
        "Preço Médio · perfis · {}  (Enter/→ abre; a novo; ? ajuda)",
        app.profiles.len()
    )))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
    app.list_area = Some(area);
    let sel = Some(app.sel);
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}
