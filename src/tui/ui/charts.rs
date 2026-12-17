use crate::report;
use crate::tui::theme::*;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Paragraph, Wrap,
};
use ratatui::Frame;
use ratatui::symbols::Marker;
use ratatui::widgets::{Axis, Chart, Dataset, GraphType};

pub(super) fn month_short(m: &str) -> String {
    let parts: Vec<&str> = m.split('-').collect();
    if parts.len() != 2 {
        return m.to_string();
    }
    let mon: usize = parts[1].parse().unwrap_or(0);
    let names = [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ];
    let name = names.get(mon.saturating_sub(1)).copied().unwrap_or("?");
    let yy = if parts[0].len() >= 4 {
        &parts[0][2..4]
    } else {
        parts[0]
    };
    format!("{name}/{yy}")
}

pub(super) fn fmt_axis_reais(v: f64) -> String {
    let a = v.abs();
    if a >= 1_000_000.0 {
        format!("R$ {:.1}M", v / 1_000_000.0).replace('.', ",")
    } else if a >= 1_000.0 {
        format!("R$ {:.1}k", v / 1_000.0).replace('.', ",")
    } else {
        format!("R$ {v:.0}")
    }
}

/// Gráfico de linha do patrimônio mensal com eixos, escala em R$ e meses.
/// Meses sem dado (`value_cents < 0`) quebram a linha em vez de interpolar.
pub(super) fn draw_wealth_chart(
    f: &mut Frame,
    area: Rect,
    title: &str,
    series: &[report::MonthRow],
    hide: bool,
) {
    let known: Vec<(usize, i64)> = series
        .iter()
        .enumerate()
        .filter(|(_, r)| r.value_cents >= 0)
        .map(|(i, r)| (i, r.value_cents))
        .collect();
    if known.is_empty() || series.len() < 2 {
        let msg = if known.is_empty() {
            "sem histórico suficiente — cadastre preços com: satofre price AAAA-MM-DD valor (ou price-import)"
        } else {
            "apenas 1 mês com dados — cadastre mais preços para ver a evolução"
        };
        let p = Paragraph::new(Span::styled(msg, Style::default().fg(MUTED)))
            .wrap(Wrap { trim: true })
            .block(panel_block(title));
        f.render_widget(p, area);
        return;
    }
    let n = series.len();
    let min_c = known.iter().map(|(_, v)| *v).min().unwrap_or(0);
    let max_c = known.iter().map(|(_, v)| *v).max().unwrap_or(0);
    let span = (max_c - min_c).max(1) as f64;
    let pad = (span * 0.08).max(100.0);
    let lo = ((min_c as f64 - pad) / 100.0).max(0.0);
    let hi = (max_c as f64 + pad) / 100.0;
    let mid = (lo + hi) / 2.0;

    let mut segments: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur_pts: Vec<(f64, f64)> = Vec::new();
    for (i, r) in series.iter().enumerate() {
        if r.value_cents >= 0 {
            cur_pts.push((i as f64, r.value_cents as f64 / 100.0));
        } else if !cur_pts.is_empty() {
            segments.push(std::mem::take(&mut cur_pts));
        }
    }
    if !cur_pts.is_empty() {
        segments.push(cur_pts);
    }
    let mut single_pts: Vec<(f64, f64)> = Vec::new();
    let mut datasets: Vec<Dataset> = Vec::new();
    for seg in &segments {
        if seg.len() >= 2 {
            datasets.push(
                Dataset::default()
                    .marker(Marker::Braille)
                    .graph_type(GraphType::Line)
                    .style(Style::default().fg(ACCENT))
                    .data(seg),
            );
        } else if seg.len() == 1 {
            single_pts.push(seg[0]);
        }
    }
    if !single_pts.is_empty() {
        datasets.push(
            Dataset::default()
                .marker(Marker::Dot)
                .graph_type(GraphType::Scatter)
                .style(Style::default().fg(ACCENT))
                .data(&single_pts),
        );
    }

    let n_lbl = if area.width >= 96 {
        5
    } else if area.width >= 50 {
        4
    } else {
        3
    }
    .min(n);
    let fracs: &[f64] = match n_lbl {
        5 => &[0.0, 0.3, 0.5, 0.7, 1.0],
        4 => &[0.0, 0.375, 0.625, 1.0],
        3 => &[0.0, 0.5, 1.0],
        _ => &[0.0, 1.0],
    };
    let xlabels: Vec<Line> = fracs
        .iter()
        .map(|fr| {
            let idx = ((n - 1) as f64 * fr).round() as usize;
            Line::from(Span::styled(
                month_short(&series[idx].month),
                Style::default().fg(MUTED),
            ))
        })
        .collect();
    let ylabel = |v: f64| -> Line<'static> {
        let txt = if hide {
            "••••".to_string()
        } else {
            fmt_axis_reais(v)
        };
        Line::from(Span::styled(txt, Style::default().fg(MUTED)))
    };
    let ylabels = vec![ylabel(lo), ylabel(mid), ylabel(hi)];
    let chart = Chart::new(datasets)
        .block(panel_block(title))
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
                .labels(ylabels),
        );
    f.render_widget(chart, area);
}

