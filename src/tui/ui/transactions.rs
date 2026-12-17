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

pub(super) fn draw_transactions(f: &mut Frame, app: &mut App, area: Rect) {
    let searching = matches!(app.mode, Mode::Search);
    let show_bar = searching || app.has_filter();
    let area = if show_bar {
        let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).split(area);
        draw_tx_filter_bar(f, app, chunks[0], searching);
        app.list_area = Some(chunks[1]);
        chunks[1]
    } else {
        app.list_area = Some(area);
        area
    };
    let visible = area.height.saturating_sub(4) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }

    let title = if show_bar {
        "Transações".to_string()
    } else {
        format!("Transações · {} de {}", app.view.len(), app.txs.len())
    };

    if app.view.is_empty() {
        let msg = if app.txs.is_empty() {
            "Nenhuma transação — tecle a para lançar a primeira."
        } else if searching {
            "Nenhuma transação com essa busca — ajuste o texto ou Esc para limpar."
        } else {
            "Nenhuma transação com esses filtros — tecle x para limpar."
        };
        let p = Paragraph::new(Span::styled(msg, Style::default().fg(MUTED))).block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }

    let rows: Vec<Row> = app
        .view
        .iter()
        .map(|t| {
            let (desc_style, muted_style, val_style) = if t.excluded {
                (Style::default().fg(DIM), Style::default().fg(DIM), Style::default().fg(DIM))
            } else {
                (
                    Style::default().fg(TEXT),
                    Style::default().fg(MUTED),
                    Style::default().fg(if t.amount < 0 { RED } else { GREEN }),
                )
            };
            Row::new(vec![
                Cell::from(Span::styled(t.date.clone(), Style::default().fg(if t.excluded { DIM } else { MUTED }))),
                Cell::from(Span::styled(trunc(&t.description, 40), desc_style)),
                Cell::from(Span::styled(t.category.clone(), muted_style)),
                cell_r(db::fmt_amount(&t.kind, t.amount), val_style),
                Cell::from(Span::styled(t.account.clone(), muted_style)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(11),
            Constraint::Min(28),
            Constraint::Length(16),
            Constraint::Length(16),
            Constraint::Length(13),
        ],
    )
    .header(hdr(&[
        ("Data", false),
        ("Descrição", false),
        ("Categoria", false),
        ("Valor", true),
        ("Conta", false),
    ]))
    .block(panel_block(&title))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));

    let sel = if app.view.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

pub(super) fn draw_tx_filter_bar(f: &mut Frame, app: &App, area: Rect, searching: bool) {
    let mut spans: Vec<Span> = vec![Span::raw(" ")];
    spans.push(Span::styled(
        " / ",
        Style::default()
            .fg(if searching { ACCENT } else { MUTED })
            .add_modifier(Modifier::BOLD),
    ));
    if searching {
        if app.f_search.is_empty() {
            spans.push(Span::styled(
                " buscar descrição, categoria ou conta…▏ ".to_string(),
                Style::default().fg(MUTED).bg(SELBG),
            ));
        } else {
            spans.push(Span::styled(
                format!(" {}▏ ", app.f_search),
                Style::default().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD),
            ));
        }
    } else if !app.f_search.is_empty() {
        spans.push(Span::styled(
            format!(" busca: \"{}\" ", app.f_search),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    } else {
        spans.push(Span::styled(" buscar… ", Style::default().fg(DIM)));
    }
    spans.push(Span::raw("  "));
    if let Some(id) = app.f_account {
        if let Some(a) = app.accounts_lite.iter().find(|a| a.id == id) {
            spans.push(Span::styled("conta: ", Style::default().fg(MUTED)));
            spans.push(Span::styled(
                format!("{} ×", trunc(&a.name, 18)),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::raw("   "));
        }
    }
    if let Some(c) = &app.f_category {
        spans.push(Span::styled("categoria: ", Style::default().fg(MUTED)));
        spans.push(Span::styled(
            format!("{} ×", trunc(c, 18)),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw("   "));
    }
    let filtered = app.view.len() != app.txs.len();
    spans.push(Span::styled(
        format!("{} de {} transações", app.view.len(), app.txs.len()),
        Style::default().fg(if filtered { ACCENT } else { DIM }),
    ));
    if !searching && app.has_filter() {
        spans.push(Span::styled("  ·  x limpar", Style::default().fg(DIM)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

