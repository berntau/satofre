//! Aba Relatórios › Indicadores: faixa de cotações, indicadores com escala
//! colorida, gráfico do preço com médias móveis e detalhe do selecionado.

use crate::market;
use crate::report::{self, Gauge, IndicatorInfo, Tone};
use crate::tui::theme::*;
use crate::tui::*;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Chart, Dataset, GraphType, Paragraph, Wrap};
use ratatui::Frame;

use super::super::charts::fmt_axis_reais;
use super::indicator_color;

const BLUE: Color = Color::Rgb(88, 166, 255);
const PURPLE: Color = Color::Rgb(188, 140, 255);
const NEUTRAL: Color = Color::Rgb(110, 118, 129);

pub(crate) const CHART_PERIODS: [usize; 5] = [90, 365, 730, 1460, 0];

fn tone_color(t: Tone) -> Color {
    match t {
        Tone::Good => GREEN,
        Tone::Neutral => NEUTRAL,
        Tone::Warm => ACCENT,
        Tone::Bad => RED,
    }
}

fn pct_span(label: &str, v: Option<f64>) -> Vec<Span<'static>> {
    let mut out = vec![Span::styled(format!("{label} "), Style::default().fg(DIM))];
    match v {
        Some(p) => out.push(Span::styled(
            format!("{p:+.1}%").replace('.', ","),
            Style::default()
                .fg(if p >= 0.0 { GREEN } else { RED })
                .add_modifier(Modifier::BOLD),
        )),
        None => out.push(Span::styled("—", Style::default().fg(DIM))),
    }
    out.push(Span::raw("   "));
    out
}

/// Barra da escala: faixas coloridas com um marcador na posição do valor.
fn gauge_spans(g: &Gauge, width: usize) -> Vec<Span<'static>> {
    if width < 3 {
        return vec![];
    }
    let span = (g.max - g.min).max(f64::EPSILON);
    let pos = (((g.value - g.min) / span).clamp(0.0, 1.0) * (width - 1) as f64).round() as usize;
    let mut out = Vec::with_capacity(width);
    for x in 0..width {
        let v = g.min + (x as f64 + 0.5) / width as f64 * span;
        let tone = g
            .bands
            .iter()
            .find(|(lim, _)| v < *lim)
            .or(g.bands.last())
            .map(|b| b.1)
            .unwrap_or(Tone::Neutral);
        if x == pos {
            out.push(Span::styled(
                "●",
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ));
        } else {
            out.push(Span::styled("━", Style::default().fg(tone_color(tone))));
        }
    }
    out
}

fn fmt_usd(v: f64) -> String {
    crate::db::fmt_brl((v * 100.0).round() as i64).replace("R$", "US$")
}

pub(in crate::tui::ui) fn draw_reports_indicadores(f: &mut Frame, app: &mut App, area: Rect) {
    let inds = report::indicators(app.conn);
    if app.ind_sel >= inds.len() {
        app.ind_sel = inds.len().saturating_sub(1);
    }
    let rows = report::price_series(app.conn);

    let list_h = (inds.len() as u16 + 2).min(area.height.saturating_sub(8));
    let tall = area.height >= list_h + 4 + 10 + 4;
    let chunks = if tall {
        Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(list_h),
            Constraint::Min(8),
            Constraint::Length(4),
        ])
        .split(area)
    } else {
        Layout::vertical([
            Constraint::Length(4),
            Constraint::Min(5),
            Constraint::Length(0),
            Constraint::Length(4),
        ])
        .split(area)
    };

    draw_market_strip(f, app, chunks[0], &rows);
    draw_indicator_list(f, app, chunks[1], &inds);
    if tall {
        draw_price_chart(f, app, chunks[2], &rows);
    }
    if let Some(ind) = inds.get(app.ind_sel) {
        draw_detail(f, chunks[3], ind);
    }
}

fn draw_market_strip(f: &mut Frame, app: &App, area: Rect, rows: &[(chrono::NaiveDate, f64)]) {
    let last = market::get(app.conn, "last_update");
    let mut title = "Mercado BTC".to_string();
    if app.market_rx.is_some() {
        title.push_str(" · atualizando…");
    } else if let Some(l) = &last {
        title.push_str(&format!(" · atualizado {}", market::ago(&l.fetched_at)));
        if l.is_stale() {
            title.push_str(" · DESATUALIZADO");
        }
    } else {
        title.push_str(" · sem dados online");
    }
    let block = panel_block(&title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let price = rows.last().map(|x| x.1);
    let usd = market::get(app.conn, "btc_usd").map(|r| r.value);
    let fx = report::fx_rate(app.conn, "USD");
    let src = market::get(app.conn, "btc_brl").map(|r| r.source).unwrap_or_default();

    let mut l1: Vec<Span> = vec![Span::styled("₿ ", Style::default().fg(ACCENT))];
    match price {
        Some(p) => l1.push(Span::styled(
            crate::db::fmt_brl((p * 100.0).round() as i64),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        )),
        None => l1.push(Span::styled("sem preço", Style::default().fg(DIM))),
    }
    if let Some(u) = usd.or_else(|| match (price, fx) {
        (Some(p), Some(r)) if r > 0.0 => Some(p / r),
        _ => None,
    }) {
        l1.push(Span::styled("   ", Style::default()));
        l1.push(Span::styled(fmt_usd(u), Style::default().fg(TEXT)));
    }
    if let Some(r) = fx {
        l1.push(Span::styled("   USD/BRL ", Style::default().fg(DIM)));
        l1.push(Span::styled(
            format!("{r:.4}").replace('.', ","),
            Style::default().fg(MUTED),
        ));
    }
    if !src.is_empty() {
        l1.push(Span::styled(format!("   · {src}"), Style::default().fg(DIM)));
    }

    let mut l2: Vec<Span> = Vec::new();
    l2.extend(pct_span("24h", report::price_change(rows, 1)));
    l2.extend(pct_span("7d", report::price_change(rows, 7)));
    l2.extend(pct_span("30d", report::price_change(rows, 30)));
    l2.extend(pct_span("1a", report::price_change(rows, 365)));
    l2.push(Span::styled(
        format!("{} dias de histórico", rows.len()),
        Style::default().fg(DIM),
    ));
    if app.offline {
        l2.push(Span::styled("   · offline", Style::default().fg(DIM)));
    } else {
        l2.push(Span::styled("   · u atualizar", Style::default().fg(DIM)));
    }
    f.render_widget(Paragraph::new(vec![Line::from(l1), Line::from(l2)]), inner);
}

fn draw_indicator_list(f: &mut Frame, app: &App, area: Rect, inds: &[IndicatorInfo]) {
    let block = panel_block("Indicadores · ↑↓ seleciona · cor = verde barato · laranja/vermelho caro");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = inner.width as usize;
    let name_w = 18usize;
    let val_w = 16usize;
    let zone_w = if w >= 100 { 22 } else { 16 };
    let src_w = if w >= 110 { 24 } else { 0 };
    let gauge_w = w
        .saturating_sub(name_w + val_w + zone_w + src_w + 4)
        .clamp(0, 48);

    let mut lines: Vec<Line> = Vec::new();
    let visible = inner.height as usize;
    let start = app.ind_sel.saturating_sub(visible.saturating_sub(1));
    for (i, ind) in inds.iter().enumerate().skip(start).take(visible) {
        let sel = i == app.ind_sel;
        let color = if ind.available { indicator_color(&ind.zone) } else { DIM };
        let base = if sel {
            Style::default().bg(SELBG)
        } else {
            Style::default()
        };
        let mut spans: Vec<Span> = vec![
            Span::styled(
                format!("{}{:<w$}", if sel { "▸" } else { " " }, trunc(ind.name, name_w - 1), w = name_w - 1),
                base.fg(if ind.available { TEXT } else { MUTED }),
            ),
            Span::styled(
                format!("{:>w$} ", trunc(&ind.value.replace('.', ","), val_w - 1), w = val_w - 1),
                base.fg(color).add_modifier(Modifier::BOLD),
            ),
        ];
        if gauge_w >= 6 {
            match &ind.gauge {
                Some(g) => spans.extend(gauge_spans(g, gauge_w)),
                None => spans.push(Span::styled(
                    "┄".repeat(gauge_w),
                    Style::default().fg(BORDER),
                )),
            }
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(
            format!(" {:<w$}", trunc(&ind.zone, zone_w), w = zone_w),
            base.fg(if ind.available { color } else { DIM }),
        ));
        if src_w > 0 {
            let src = if ind.source == "local" {
                "calculado local".to_string()
            } else if ind.age.is_empty() {
                ind.source.clone()
            } else {
                format!("{} {}", ind.source.replace(".com", ""), ind.age)
            };
            spans.push(Span::styled(
                format!(" {}", trunc(&src, src_w - 1)),
                base.fg(if ind.stale && ind.source != "local" { ACCENT } else { DIM }),
            ));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_price_chart(f: &mut Frame, app: &App, area: Rect, rows: &[(chrono::NaiveDate, f64)]) {
    let period = app.chart_days;
    let period_lbl = match period {
        0 => "tudo".to_string(),
        d if d % 365 == 0 => format!("{} ano{}", d / 365, if d >= 730 { "s" } else { "" }),
        d => format!("{d} dias"),
    };
    let title = format!("Preço BTC/BRL · {period_lbl}");
    if rows.len() < 2 {
        let p = Paragraph::new(Span::styled(
            "sem histórico de preços — tecle u para baixar (Binance, desde 2020)",
            Style::default().fg(MUTED),
        ))
        .wrap(Wrap { trim: true })
        .block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }
    let sma200 = report::sma_series(rows, 200);
    let sma1400 = report::sma_series(rows, 1400);
    let start = if period == 0 { 0 } else { rows.len().saturating_sub(period) };
    let n = rows.len() - start;

    let price: Vec<(f64, f64)> = rows[start..]
        .iter()
        .enumerate()
        .map(|(i, r)| (i as f64, r.1))
        .collect();
    let ma = |s: &[Option<f64>]| -> Vec<(f64, f64)> {
        s[start..]
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|v| (i as f64, v)))
            .collect()
    };
    let ma200 = ma(&sma200);
    let ma1400 = ma(&sma1400);

    let all = price.iter().chain(ma200.iter()).chain(ma1400.iter()).map(|p| p.1);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for v in all {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let pad = ((hi - lo) * 0.06).max(1.0);
    lo = (lo - pad).max(0.0);
    hi += pad;

    let mut datasets = Vec::new();
    if !ma1400.is_empty() {
        datasets.push(
            Dataset::default()
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .style(Style::default().fg(PURPLE))
                .data(&ma1400),
        );
    }
    if !ma200.is_empty() {
        datasets.push(
            Dataset::default()
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .style(Style::default().fg(BLUE))
                .data(&ma200),
        );
    }
    datasets.push(
        Dataset::default()
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(ACCENT))
            .data(&price),
    );

    let date_lbl = |i: usize| -> Line<'static> {
        Line::from(Span::styled(
            rows[start + i].0.format(if n > 400 { "%m/%Y" } else { "%d/%m/%y" }).to_string(),
            Style::default().fg(MUTED),
        ))
    };
    let xlabels = vec![date_lbl(0), date_lbl((n - 1) / 2), date_lbl(n - 1)];
    let yl = |v: f64| Line::from(Span::styled(fmt_axis_reais(v), Style::default().fg(MUTED)));

    // título com as cores de cada série
    let block = ratatui::widgets::Block::default()
        .borders(ratatui::widgets::Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL).fg(TEXT))
        .title(Line::from(vec![
        Span::styled(format!(" Preço BTC/BRL · {period_lbl} (t) · "), Style::default().fg(MUTED)),
        Span::styled("━ preço ", Style::default().fg(ACCENT)),
        Span::styled("━ média 200d ", Style::default().fg(BLUE)),
        Span::styled("━ média 200 semanas ", Style::default().fg(PURPLE)),
    ]));
    let chart = Chart::new(datasets)
        .block(block)
        .x_axis(
            Axis::default()
                .bounds([0.0, (n - 1) as f64])
                .style(Style::default().fg(BORDER))
                .labels(xlabels),
        )
        .y_axis(
            Axis::default()
                .bounds([lo, hi])
                .style(Style::default().fg(BORDER))
                .labels(vec![yl(lo), yl((lo + hi) / 2.0), yl(hi)]),
        );
    f.render_widget(chart, area);
}

fn draw_detail(f: &mut Frame, area: Rect, ind: &IndicatorInfo) {
    let mut title = format!("{} · {}", ind.name, ind.zone);
    if ind.source != "local" && !ind.age.is_empty() {
        title.push_str(&format!(" · fonte {} ({})", ind.source, ind.age));
    } else if ind.source == "local" {
        title.push_str(" · calculado da série diária de preços");
    }
    let block = panel_block(&title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![Line::from(Span::styled(
        ind.detail.clone(),
        Style::default().fg(MUTED),
    ))];
    if let Some(g) = &ind.gauge {
        lines.push(Line::from(Span::styled(
            format!("escala: {} … {}", g.labels.0, g.labels.1),
            Style::default().fg(DIM),
        )));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}
