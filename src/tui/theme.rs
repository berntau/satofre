use ratatui::layout::Alignment;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Padding, Row};
use crate::db;
use super::format::*;

// ------------------------------- tema -------------------------------
pub(super) const BG: Color = Color::Rgb(13, 17, 23);
pub(super) const PANEL: Color = Color::Rgb(22, 27, 34);
pub(super) const BORDER: Color = Color::Rgb(48, 54, 61);
pub(super) const ACCENT: Color = Color::Rgb(247, 147, 26);
pub(super) const GREEN: Color = Color::Rgb(63, 185, 80);
pub(super) const RED: Color = Color::Rgb(248, 81, 73);
pub(super) const MUTED: Color = Color::Rgb(139, 148, 158);
pub(super) const TEXT: Color = Color::Rgb(230, 237, 243);
pub(super) const DIM: Color = Color::Rgb(72, 79, 88);
pub(super) const SELBG: Color = Color::Rgb(48, 54, 61);

// Ícones Unicode universais (BMP, sem Private Use Area / Nerd Font):
// aparecem em qualquer terminal/fonte com fallback de símbolos do sistema.
pub(super) const ICON_HOME: &str = "⌂"; // casa
pub(super) const ICON_RESUMO: &str = "▦"; // grade / dashboard
pub(super) const ICON_TX: &str = "⇄"; // troca / transações
pub(super) const ICON_FIXOS: &str = "↻"; // recorrente
pub(super) const ICON_ATIVOS: &str = "◈"; // gema / ativos
pub(super) const ICON_PRECO: &str = "₿"; // bitcoin
pub(super) const ICON_RELATORIOS: &str = "◔"; // gráfico
pub(super) const ICON_HELP: &str = "?";
pub(super) const ICON_QUIT: &str = "✕";
pub(super) const ICON_EXPORT: &str = "⇧";
pub(super) const ICON_IMPORT: &str = "⇩";
pub(super) const ICON_BOLT: &str = "↯";
pub(super) const TAB_ICONS: [&str; 6] = [
    ICON_RESUMO,
    ICON_TX,
    ICON_FIXOS,
    ICON_ATIVOS,
    ICON_PRECO,
    ICON_RELATORIOS,
];

// Logotipo em blocos (estilo ANSI Shadow, 6 linhas x 64 colunas)
pub(super) const LOGO_LINES: [&str; 6] = [
    "███████╗  █████╗  ████████╗  ██████╗  ███████╗ ██████╗  ███████╗",
    "██╔════╝ ██╔══██╗ ╚══██╔══╝ ██╔═══██╗ ██╔════╝ ██╔══██╗ ██╔════╝",
    "╚█████╗  ███████║    ██║    ██║   ██║ █████╗   ██████╔╝ █████╗  ",
    " ╚═══██╗ ██╔══██║    ██║    ██║   ██║ ██╔══╝   ██╔══██╗ ██╔══╝  ",
    "███████║ ██║  ██║    ██║    ╚██████╔╝ ██║      ██║  ██║ ███████╗",
    "╚══════╝ ╚═╝  ╚═╝    ╚═╝     ╚═════╝  ╚═╝      ╚═╝  ╚═╝ ╚══════╝",
];

pub(super) fn v_brl(hide: bool, cents: i64) -> String {
    if hide { "••••••".to_string() } else { db::fmt_brl(cents) }
}

pub(super) fn v_int(hide: bool, n: i64) -> String {
    if hide { "••••••".to_string() } else { fmt_int(n) }
}

pub(super) fn panel_block(title: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL).fg(TEXT))
        .padding(Padding::horizontal(1))
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(MUTED),
        ))
}

pub(super) fn cell_r(s: String, style: Style) -> Cell<'static> {
    Cell::from(Text::from(
        Line::from(Span::styled(s, style)).alignment(Alignment::Right),
    ))
}

pub(super) fn hdr(cols: &[(&'static str, bool)]) -> Row<'static> {
    let style = Style::default().fg(MUTED).add_modifier(Modifier::BOLD);
    Row::new(
        cols.iter()
            .map(|(c, right)| {
                if *right {
                    Cell::from(Text::from(
                        Line::from(Span::styled(*c, style)).alignment(Alignment::Right),
                    ))
                } else {
                    Cell::from(Span::styled(*c, style))
                }
            })
            .collect::<Vec<_>>(),
    )
}

pub(super) fn label_span(label: &str, focused: bool) -> Span<'static> {
    let style = if focused {
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(MUTED)
    };
    Span::styled(format!("{:<14}", label), style)
}

pub(super) fn input_span(value: &str, focused: bool, is_text: bool) -> Span<'static> {
    let shown = if is_text && focused {
        format!("{value}▏")
    } else {
        value.to_string()
    };
    let style = if focused {
        Style::default().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(TEXT).bg(Color::Rgb(33, 38, 45))
    };
    Span::styled(format!(" {shown:<28} "), style)
}

pub(super) fn price_change_pct(conn: &rusqlite::Connection) -> Option<f64> {
    let mut st = conn
        .prepare("SELECT btc_brl FROM prices ORDER BY date DESC LIMIT 2")
        .ok()?;
    let vals: Vec<f64> = st
        .query_map([], |r| r.get::<_, f64>(0))
        .ok()?
        .filter_map(|r| r.ok())
        .collect();
    if vals.len() < 2 || vals[1] <= 0.0 {
        None
    } else {
        Some((vals[0] / vals[1] - 1.0) * 100.0)
    }
}

pub(super) fn sidebar_width(width: u16) -> u16 {
    if width >= 116 {
        22
    } else if width >= 110 {
        20
    } else {
        0
    }
}


