use crate::db;
use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{
    Cell, Paragraph, Row, Table, TableState,
};
use ratatui::Frame;

pub(super) fn draw_fixed(f: &mut Frame, app: &mut App, area: Rect) {
    app.list_area = Some(area);
    let visible = area.height.saturating_sub(4) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }

    let mut total_fiat = 0i64;
    let mut paid_fiat = 0i64;
    let mut active = 0usize;
    let mut paid_count = 0usize;
    for x in &app.fixed {
        if !x.enabled {
            continue;
        }
        active += 1;
        if x.account_kind != "btc" {
            total_fiat += x.amount;
            if app.fixed_paid.contains_key(&x.id) {
                paid_fiat += x.amount;
            }
        }
        if app.fixed_paid.contains_key(&x.id) {
            paid_count += 1;
        }
    }
    let title = format!(
        "Fixos · {} · pagos {}/{} · {} de {}",
        app.fixed_month,
        paid_count,
        active,
        db::fmt_brl(paid_fiat),
        db::fmt_brl(total_fiat)
    );

    if app.fixed.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhuma despesa fixa — tecle a para criar.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }

    let rows: Vec<Row> = app
        .fixed
        .iter()
        .map(|x| {
            let paid = app.fixed_paid.contains_key(&x.id);
            let (status_txt, status_color) = if !x.enabled {
                ("inativa", DIM)
            } else if paid {
                ("● pago", GREEN)
            } else {
                ("○ pendente", ACCENT)
            };
            let dim = !x.enabled;
            let name_style = Style::default().fg(if dim { DIM } else { TEXT });
            let muted = Style::default().fg(if dim { DIM } else { MUTED });
            Row::new(vec![
                Cell::from(Span::styled(status_txt, Style::default().fg(status_color))),
                Cell::from(Span::styled(trunc(&x.name, 26), name_style)),
                cell_r(format!("{:02}", x.day), muted),
                cell_r(
                    db::fmt_amount(&x.account_kind, x.amount),
                    if dim { Style::default().fg(DIM) } else { Style::default().fg(TEXT).add_modifier(Modifier::BOLD) },
                ),
                Cell::from(Span::styled(x.account_name.clone(), muted)),
                Cell::from(Span::styled(x.category_name.clone(), muted)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(11),
            Constraint::Min(20),
            Constraint::Length(4),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
        ],
    )
    .header(hdr(&[
        ("Status", false),
        ("Nome", false),
        ("Dia", true),
        ("Valor", true),
        ("Conta", false),
        ("Categoria", false),
    ]))
    .block(panel_block(&title))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));

    let sel = if app.fixed.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

