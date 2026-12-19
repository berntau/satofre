use crate::db;
use crate::report;
use crate::tui::theme::*;
use crate::tui::*;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph};
use ratatui::Frame;

use super::reports::draw_card;

fn asset_kind_color(kind: &str) -> Color {
    match kind {
        "Ação" => GREEN,
        "ETF" => Color::Rgb(88, 166, 255),
        "Cripto" => ACCENT,
        "Commodity" => Color::Rgb(210, 168, 255),
        _ => MUTED,
    }
}

fn fmt_cur(currency: &str, v: f64) -> String {
    if currency.eq_ignore_ascii_case("BRL") {
        return db::fmt_brl((v * 100.0).round() as i64);
    }
    let neg = v < 0.0;
    let cents = (v.abs() * 100.0).round() as i64;
    let cents_str = (cents % 100).to_string();
    format!(
        "{currency} {}{},{:0>2}",
        if neg { "-" } else { "" },
        fmt_int(cents / 100),
        cents_str
    )
}

/// Quantidade no padrão brasileiro: 1.250 · 3,367 · 0,5.
fn fmt_qty(v: f64) -> String {
    let s = trim_float(v);
    let (int, dec) = s.split_once('.').unwrap_or((&s, ""));
    let int = fmt_int(int.parse::<i64>().unwrap_or(0));
    if dec.is_empty() { int } else { format!("{int},{dec}") }
}

fn card_line(label: &str, value: &str, width: usize, value_color: Color) -> Line<'static> {
    let lab = trunc(label, width.saturating_sub(4));
    let val = trunc(value, width);
    let gap = width
        .saturating_sub(lab.chars().count() + val.chars().count())
        .max(1);
    Line::from(vec![
        Span::styled(lab, Style::default().fg(MUTED)),
        Span::raw(" ".repeat(gap)),
        Span::styled(
            val,
            Style::default().fg(value_color).add_modifier(Modifier::BOLD),
        ),
    ])
}

fn draw_asset_card(
    f: &mut Frame,
    area: Rect,
    a: &db::AssetRow,
    selected: bool,
    rate: Option<f64>,
    btc_price: Option<f64>,
    credit_to: Option<&str>,
) {
    if area.width < 12 || area.height < 3 {
        return;
    }
    let kind_color = asset_kind_color(&a.kind);
    let border_col = if selected { ACCENT } else { kind_color };
    let title_style = if selected {
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(kind_color).add_modifier(Modifier::BOLD)
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_col))
        .style(Style::default().bg(PANEL).fg(TEXT))
        .padding(Padding::horizontal(1))
        .title(Span::styled(
            match credit_to {
                Some(acc) => format!(" {} · {} · ↻ {} ", a.name, a.kind, acc),
                None => format!(" {} · {} ", a.name, a.kind),
            },
            title_style,
        ));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = inner.width as usize;
    let value = a.quantity * a.price;
    // valor convertido para sats (BRL → BTC pelo último preço)
    let to_sats = |v: f64| -> Option<i64> {
        let r = rate?;
        let p = btc_price?;
        Some((v * r / p * 1e8).round() as i64)
    };
    let brl_is_native = a.currency.eq_ignore_ascii_case("BRL");
    let mut lines: Vec<Line> = vec![
        card_line("Qtd", &fmt_qty(a.quantity), w, TEXT),
        card_line("Preço", &fmt_cur(&a.currency, a.price), w, TEXT),
        card_line("Valor", &fmt_cur(&a.currency, value), w, ACCENT),
    ];
    // segunda linha de valor: em reais (ativo estrangeiro) ou em sats (ativo em BRL)
    match rate {
        None => lines.push(Line::from(Span::styled(
            trunc(" ⚠ sem câmbio — fora do patrimônio", w),
            Style::default().fg(RED),
        ))),
        Some(r) if !brl_is_native => lines.push(card_line(
            "Em reais",
            &db::fmt_brl((value * r * 100.0).round() as i64),
            w,
            TEXT,
        )),
        Some(_) => lines.push(card_line(
            "Em sats",
            &to_sats(value)
                .map(|s| format!("{} sats", fmt_int(s)))
                .unwrap_or_else(|| "—".into()),
            w,
            TEXT,
        )),
    }
    // dividendo total por dia (quantidade × dividendo por ação), não por ação
    if a.dividend_per_share > 0.0 {
        let day = a.quantity * a.dividend_per_share;
        let txt = match to_sats(day) {
            Some(s) => format!("{} · {} sats", fmt_cur(&a.currency, day), fmt_int(s)),
            None => fmt_cur(&a.currency, day),
        };
        lines.push(card_line("Div./dia", &txt, w, GREEN));
    } else {
        lines.push(card_line("Div./dia", "— (e p/ definir)", w, DIM));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_assets(f: &mut Frame, app: &mut App, area: Rect) {
    app.list_area = None;
    if app.assets.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhum ativo — tecle a para adicionar (ações, cripto, ETF...).",
            Style::default().fg(MUTED),
        ))
        .block(panel_block("Ativos"));
        f.render_widget(p, area);
        return;
    }

    let (total_brl_cents, missing_fx) = report::assets_value_brl(app.conn);
    let price = app.price.filter(|p| *p > 0.0);
    let sats_equiv = price.map(|p| {
        (total_brl_cents as f64 / 100.0 / p * 1e8).round() as i64
    });

    // totais por moeda
    let mut totals: Vec<(String, f64)> = Vec::new();
    for a in &app.assets {
        let v = a.quantity * a.price;
        if let Some(t) = totals.iter_mut().find(|(c, _)| *c == a.currency) {
            t.1 += v;
        } else {
            totals.push((a.currency.clone(), v));
        }
    }
    let included_count = app
        .assets
        .iter()
        .filter(|a| {
            a.currency.eq_ignore_ascii_case("BRL")
                || report::fx_rate(app.conn, &a.currency).is_some()
        })
        .count();

    // summary rows (direita)
    let n_assets = app.assets.len();
    let mut sum_rows: Vec<(String, String, Option<Color>)> = vec![if included_count == n_assets {
        ("Ativos".into(), n_assets.to_string(), Some(TEXT))
    } else {
        ("No patrimônio".into(), format!("{included_count} de {n_assets}"), Some(TEXT))
    }];
    sum_rows.push((
        "Valor total".into(),
        if total_brl_cents > 0 { db::fmt_brl(total_brl_cents) } else { "—".to_string() },
        Some(ACCENT),
    ));
    sum_rows.push((
        "Em sats".into(),
        sats_equiv
            .map(|s| format!("{} sats", fmt_int(s)))
            .unwrap_or_else(|| "—".to_string()),
        Some(ACCENT),
    ));
    // por moeda só quando há mais de uma (com uma só, repetiria o total)
    if totals.len() > 1 {
        sum_rows.push(("".into(), "".into(), None));
        for (cur, v) in totals.iter().take(4) {
            sum_rows.push((format!("Em {cur}"), fmt_cur(cur, *v), None));
        }
    } else if let Some((cur, v)) = totals.first().filter(|(c, _)| !c.eq_ignore_ascii_case("BRL")) {
        sum_rows.push((format!("Valor em {cur}"), fmt_cur(cur, *v), None));
    }
    if !missing_fx.is_empty() {
        sum_rows.push((
            "Sem câmbio".into(),
            missing_fx.join(", "),
            Some(RED),
        ));
    }

    let (div_brl, div_sats) = report::daily_dividend(app.conn);
    let right_w: u16 = if area.width >= 90 { 34 } else { 28 };
    let cols = Layout::horizontal([Constraint::Min(36), Constraint::Length(right_w)])
        .split(area);
    let left = cols[0];
    let right = cols[1];

    // coluna direita: resumo + renda estimada
    let sum_h = (sum_rows.len() as u16 + 2).min(right.height);
    let renda_h = if div_brl > 0.0 { 6 } else { 0 };
    let rchunks = Layout::vertical([
        Constraint::Length(sum_h),
        Constraint::Length(1),
        Constraint::Length(renda_h),
    ])
    .split(right);
    draw_card(f, rchunks[0], "Resumo do portfólio", &sum_rows);
    if div_brl > 0.0 {
        let mut div_rows: Vec<(String, String, Option<Color>)> = vec![
            (
                "Por dia útil".into(),
                v_brl(false, (div_brl * 100.0).round() as i64),
                Some(GREEN),
            ),
            (
                "Por mês (~21 dias)".into(),
                v_brl(false, (div_brl * 100.0 * satofre::service::TRADING_DAYS_PER_MONTH).round() as i64),
                Some(GREEN),
            ),
        ];
        if let Some(sats) = div_sats {
            let daily = sats.round() as i64;
            div_rows.push((
                "Sats/dia útil".into(),
                format!("{} sats", fmt_int(daily)),
                Some(ACCENT),
            ));
            div_rows.push((
                "Em sats/mês".into(),
                format!("{} sats", fmt_int((sats * satofre::service::TRADING_DAYS_PER_MONTH).round() as i64)),
                Some(ACCENT),
            ));
        } else {
            div_rows.push((
                "Em sats".into(),
                "defina o preço do BTC".into(),
                Some(DIM),
            ));
        }
        draw_card(f, rchunks[2], "Renda estimada", &div_rows);
    }

    // grade de cards (esquerda)
    let n = app.assets.len();
    let cols_n = if left.width >= 60 { 2usize } else { 1usize };
    let col_w = (left.width.saturating_sub(cols_n as u16 - 1)) / cols_n as u16;
    const CARD_H: u16 = 7;
    const GAP: u16 = 1;
    let stride = CARD_H + GAP;
    let visible_rows = ((left.height + GAP) / stride).max(1) as usize;
    let total_rows = (n + cols_n - 1) / cols_n;
    let sel_row = app.sel / cols_n;
    let max_off = total_rows.saturating_sub(visible_rows);
    if app.offset > max_off {
        app.offset = max_off;
    }
    if sel_row < app.offset {
        app.offset = sel_row;
    }
    if sel_row >= app.offset + visible_rows {
        app.offset = sel_row + 1 - visible_rows;
    }
    let first = app.offset * cols_n;
    let last = ((app.offset + visible_rows) * cols_n).min(n);
    for idx in first..last {
        let rel = idx - first;
        let row = rel / cols_n;
        let col = rel % cols_n;
        let x = left.x + col as u16 * (col_w + 1);
        let y = left.y + row as u16 * stride;
        if y + CARD_H > left.y + left.height {
            break;
        }
        let card_area = Rect::new(x, y, col_w, CARD_H);
        let a = &app.assets[idx];
        let rate = if a.currency.eq_ignore_ascii_case("BRL") {
            Some(1.0)
        } else {
            report::fx_rate(app.conn, &a.currency)
        };
        let credit_to = a
            .dividend_account_id
            .and_then(|id| app.accounts_lite.iter().find(|x| x.id == id))
            .map(|x| x.name.as_str());
        draw_asset_card(f, card_area, a, idx == app.sel, rate, price, credit_to);
    }
}
