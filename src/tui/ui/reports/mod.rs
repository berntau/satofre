use crate::db;
use crate::report;
use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Cell, Paragraph, Row, Table, Wrap,
};
use ratatui::Frame;
use super::charts::{draw_wealth_chart, month_short};

mod summary;
use summary::draw_reports_resumo;

pub(super) fn indicator_color(zone: &str) -> Color {
    let z = zone.to_lowercase();
    if z.contains("sobrevalorizado")
        || z.contains("sobrecomprado")
        || z.contains("topo")
        || z.contains("aquecido")
        || z.contains("estendido")
        || z.contains("bull")
    {
        RED
    } else if z.contains("oportunidade")
        || z.contains("acumulação")
        || z.contains("subvalorizado")
        || z.contains("sobrevendido")
        || z.contains("fundo")
        || z.contains("longe do topo")
    {
        GREEN
    } else {
        TEXT
    }
}

/// Card simples de dashboard: linhas rótulo (esq.) + valor alinhado à direita.
pub(super) fn draw_card(
    f: &mut Frame,
    area: Rect,
    title: &str,
    rows: &[(String, String, Option<Color>)],
) {
    if area.width < 8 || area.height < 3 {
        return;
    }
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let max_rows = inner.height as usize;
    let total_w = inner.width as usize;
    let label_w = (total_w * 52 / 100).clamp(8, total_w.saturating_sub(6));
    let val_w = total_w.saturating_sub(label_w).max(1);
    let mut lines: Vec<Line> = Vec::new();
    for (label, value, color) in rows.iter().take(max_rows) {
        let lab = trunc(label, label_w.saturating_sub(1));
        let val = trunc(value, val_w);
        let gap = total_w.saturating_sub(lab.chars().count() + val.chars().count());
        let vstyle = Style::default()
            .fg(color.unwrap_or(TEXT))
            .add_modifier(Modifier::BOLD);
        lines.push(Line::from(vec![
            Span::styled(lab, Style::default().fg(MUTED)),
            Span::raw(" ".repeat(gap.max(1))),
            Span::styled(val, vstyle),
        ]));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_reports(f: &mut Frame, app: &mut App, area: Rect) {
    let top = Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).split(area);
    let pages = [
        "Resumo",
        "Patrimônio",
        "Fluxo",
        "Sats",
        "Categorias",
        "Indicadores",
    ];
    let mut spans: Vec<Span> = vec![Span::raw(" ")];
    let mut cursor_x = top[0].x + 1;
    for (i, p) in pages.iter().enumerate() {
        let label = format!(" {p} ");
        let w = label.chars().count() as u16;
        app.page_hits.push(Rect::new(cursor_x, top[0].y, w, 1));
        cursor_x = cursor_x.saturating_add(w);
        if i == app.report_page {
            spans.push(Span::styled(
                label,
                Style::default().bg(ACCENT).fg(BG).add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(label, Style::default().fg(MUTED)));
        }
    }
    spans.push(Span::styled("  ·  mês ", Style::default().fg(DIM)));
    spans.push(Span::styled(
        format!("‹ {} ›", app.report_month),
        Style::default().fg(TEXT),
    ));
    if app.report_page == 1 {
        spans.push(Span::styled(
            format!("  ·  {}m (t)", app.evo_months),
            Style::default().fg(MUTED),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), top[0]);
    let body = top[1];

    let t = report::totals_now(app.conn);
    let price = t.price.unwrap_or(0.0);
    let mr = report::month_report(app.conn, &app.report_month).unwrap_or(report::MonthReport {
        month: app.report_month.clone(),
        income_cents: 0,
        expense_cents: 0,
        btc_in_sats: 0,
        btc_out_sats: 0,
        btc_bought_sats: 0,
        btc_sold_sats: 0,
        btc_asset_sats: 0,
        btc_net_change_sats: 0,
        btc_other_sats: 0,
        by_category: vec![],
        income_by_category: vec![],
    });
    let ath = report::ath_and_max(app.conn).ok();
    let stats = report::statistics(app.conn).ok();
    let sm = report::stack_metrics(app.conn);

    match app.report_page {
        1 => draw_reports_evolution(f, app, body),
        2 => draw_reports_fluxo(f, app, body),
        3 => draw_reports_sats(f, app, body),
        4 => draw_reports_categories(f, app, body, &mr, price),
        5 => draw_reports_indicadores(f, app, body),
        _ => draw_reports_resumo(f, app, body, &t, price, &ath, &stats, &sm),
    }
}


pub(super) fn draw_reports_fluxo(f: &mut Frame, app: &mut App, area: Rect) {
    let table_area = if area.height >= 16 {
        let parts = Layout::vertical([Constraint::Length(7), Constraint::Min(6)]).split(area);
        let top = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(parts[0]);
        let burn_rows: Vec<(String, String, Option<Color>)> =
            if let Ok(b) = report::burn_rate(app.conn, &app.report_month) {
                let proj = match b.projected_cents {
                    Some(p) => db::fmt_brl(p),
                    None => "a partir do dia 5".into(),
                };
                vec![
                    ("Gasto até agora".into(), db::fmt_brl(b.spent_cents), None),
                    (
                        "Gasto médio diário".into(),
                        db::fmt_brl(b.avg_daily_cents),
                        None,
                    ),
                    ("Projeção fim do mês".into(), proj, None),
                    (
                        "Mediana mensal (12m)".into(),
                        db::fmt_brl(b.median_cents),
                        None,
                    ),
                    (
                        "vs mediana".into(),
                        b.vs_median_pct
                            .map(|v| format!("{v:+.1}%"))
                            .unwrap_or_else(|| "—".into()),
                        b.vs_median_pct.map(|v| if v >= 0.0 { RED } else { GREEN }),
                    ),
                ]
            } else {
                vec![("Taxa de queima".into(), "—".into(), Some(DIM))]
            };
        let fv_rows: Vec<(String, String, Option<Color>)> =
            if let Ok(fv) = report::fixed_vs_variable(app.conn, &app.report_month) {
                let total = (fv.fixed_cents + fv.variable_cents).max(1);
                vec![
                    (
                        "Fixas".into(),
                        format!(
                            "{} ({:.0}%)",
                            db::fmt_brl(fv.fixed_cents),
                            fv.fixed_cents as f64 / total as f64 * 100.0
                        ),
                        None,
                    ),
                    (
                        "Variáveis".into(),
                        format!(
                            "{} ({:.0}%)",
                            db::fmt_brl(fv.variable_cents),
                            fv.variable_cents as f64 / total as f64 * 100.0
                        ),
                        None,
                    ),
                    (
                        "Total".into(),
                        db::fmt_brl(fv.fixed_cents + fv.variable_cents),
                        Some(ACCENT),
                    ),
                ]
            } else {
                vec![("Fixas vs variáveis".into(), "—".into(), Some(DIM))]
            };
        draw_card(
            f,
            top[0],
            &format!("Taxa de queima · {}", app.report_month),
            &burn_rows,
        );
        draw_card(
            f,
            top[1],
            &format!("Fixas vs variáveis · {}", app.report_month),
            &fv_rows,
        );
        parts[1]
    } else {
        area
    };
    draw_reports_monthly(f, app, table_area);
}

pub(super) fn draw_reports_monthly(f: &mut Frame, app: &mut App, area: Rect) {
    let rows_data = report::monthly_totals(app.conn, &app.report_month, 12).unwrap_or_default();
    if rows_data.is_empty() {
        let p = Paragraph::new(Span::styled("Sem dados.", Style::default().fg(MUTED)))
            .block(panel_block("Totais mensais"));
        f.render_widget(p, area);
        return;
    }
    let pct = |v: Option<f64>| match v {
        Some(x) => format!("{x:+.1}%"),
        None => "—".to_string(),
    };
    let rows: Vec<Row> = rows_data
        .iter()
        .map(|m| {
            let total = if m.total_cents < 0 {
                "—".to_string()
            } else {
                db::fmt_brl(m.total_cents)
            };
            let color_m = m
                .pct_prev_month
                .map(|x| if x >= 0.0 { GREEN } else { RED })
                .unwrap_or(DIM);
            Row::new(vec![
                Cell::from(Span::styled(m.month.clone(), Style::default().fg(MUTED))),
                cell_r(total, Style::default().fg(TEXT)),
                cell_r(pct(m.pct_prev_month), Style::default().fg(color_m)),
                cell_r(pct(m.pct_prev_year), Style::default().fg(MUTED)),
                cell_r(db::fmt_brl(m.income_cents), Style::default().fg(GREEN)),
                cell_r(db::fmt_brl(m.expense_cents), Style::default().fg(RED)),
                cell_r(fmt_int(m.btc_bought_sats), Style::default().fg(ACCENT)),
                cell_r(fmt_int(m.btc_sold_sats), Style::default().fg(ACCENT)),
                cell_r(fmt_int(m.btc_income_sats), Style::default().fg(ACCENT)),
                cell_r(fmt_int(m.btc_expense_sats), Style::default().fg(MUTED)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(7),
            Constraint::Length(12),
            Constraint::Length(6),
            Constraint::Length(6),
            Constraint::Length(9),
            Constraint::Length(9),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(6),
            Constraint::Length(8),
        ],
    )
    .header(hdr(&[
        ("Mês", false),
        ("Patrimônio", true),
        ("% mês", true),
        ("% ano", true),
        ("Receitas", true),
        ("Despesas", true),
        ("BTC comp", true),
        ("BTC vend", true),
        ("Renda", true),
        ("Desp BTC", true),
    ]))
    .block(panel_block("Totais mensais · 12 meses"));
    f.render_widget(table, area);
}

pub(super) fn draw_reports_categories(
    f: &mut Frame,
    _app: &mut App,
    area: Rect,
    mr: &report::MonthReport,
    _price: f64,
) {
    let cols =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).split(area);
    // despesas
    if mr.by_category.is_empty() {
        let p = Paragraph::new(Span::styled("Sem despesas.", Style::default().fg(MUTED)))
            .block(panel_block("Despesas por categoria"));
        f.render_widget(p, cols[0]);
    } else {
        let total = mr.expense_cents.max(1);
        let rows: Vec<Row> = mr
            .by_category
            .iter()
            .map(|(c, v)| {
                Row::new(vec![
                    Cell::from(Span::styled(trunc(c, 18), Style::default().fg(TEXT))),
                    cell_r(db::fmt_brl(*v), Style::default().fg(RED)),
                    cell_r(
                        format!("{:.0}%", *v as f64 / total as f64 * 100.0),
                        Style::default().fg(MUTED),
                    ),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Min(12),
                Constraint::Length(13),
                Constraint::Length(4),
            ],
        )
        .header(hdr(&[("Despesas", false), ("Valor", true), ("%", true)]))
        .block(panel_block(&format!(
            "Despesas · {} · {}",
            mr.month,
            db::fmt_brl(mr.expense_cents)
        )));
        f.render_widget(table, cols[0]);
    }
    // receitas
    if mr.income_by_category.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Sem receitas em reais.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block("Receitas por categoria"));
        f.render_widget(p, cols[1]);
    } else {
        let total = mr.income_cents.max(1);
        let rows: Vec<Row> = mr
            .income_by_category
            .iter()
            .map(|(c, v)| {
                Row::new(vec![
                    Cell::from(Span::styled(trunc(c, 18), Style::default().fg(TEXT))),
                    cell_r(db::fmt_brl(*v), Style::default().fg(GREEN)),
                    cell_r(
                        format!("{:.0}%", *v as f64 / total as f64 * 100.0),
                        Style::default().fg(MUTED),
                    ),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Min(12),
                Constraint::Length(13),
                Constraint::Length(4),
            ],
        )
        .header(hdr(&[("Receitas", false), ("Valor", true), ("%", true)]))
        .block(panel_block(&format!(
            "Receitas · {} · {}",
            mr.month,
            db::fmt_brl(mr.income_cents)
        )));
        f.render_widget(table, cols[1]);
    }
}

pub(super) fn draw_reports_indicadores(f: &mut Frame, app: &mut App, area: Rect) {
    let inds = report::indicators(app.conn);
    let chunks = Layout::vertical([Constraint::Min(5), Constraint::Length(4)]).split(area);
    let rows: Vec<Row> = inds
        .iter()
        .map(|ind| {
            let color = if ind.available {
                indicator_color(&ind.zone)
            } else {
                DIM
            };
            Row::new(vec![
                Cell::from(Span::styled(
                    ind.name.to_string(),
                    Style::default().fg(if ind.available { TEXT } else { MUTED }),
                )),
                cell_r(
                    ind.value.clone(),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Cell::from(Span::styled(
                    ind.zone.clone(),
                    Style::default().fg(if ind.available { MUTED } else { DIM }),
                )),
                Cell::from(Span::styled(
                    trunc(&ind.detail, 48),
                    Style::default().fg(DIM),
                )),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(20),
            Constraint::Min(20),
        ],
    )
    .header(hdr(&[
        ("Indicador", false),
        ("Valor", true),
        ("Leitura", false),
        ("Regra / observação", false),
    ]))
    .block(panel_block(
        "Indicadores do mercado BTC · calculados da série diária de preços",
    ));
    f.render_widget(table, chunks[0]);
    let note = panel_block("observação");
    let inner = note.inner(chunks[1]);
    f.render_widget(note, chunks[1]);
    let txt = vec![
        Line::from(Span::styled(
            "Indicadores de razão (Mayer, 200W MA, RSI, Pi Cycle, Puell) usam a série de preços diários; ATH do BTC usa o histórico de preços; Power Law usa USD (câmbio fx).",
            Style::default().fg(MUTED),
        )),
        Line::from(Span::styled(
            "Rainbow, Medo & Ganância e Dominância BTC dependem de busca online opt-in (fase R11) — ainda sem cache.",
            Style::default().fg(DIM),
        )),
    ];
    f.render_widget(Paragraph::new(txt).wrap(Wrap { trim: true }), inner);
}

pub(super) fn draw_reports_sats(f: &mut Frame, app: &mut App, area: Rect) {
    let data = report::sats_metrics(app.conn, &app.report_month, 12).unwrap_or_default();
    let rows: Vec<Row> = data
        .iter()
        .map(|m| {
            let vcolor = if m.velocity_sats >= 0 { GREEN } else { RED };
            Row::new(vec![
                Cell::from(Span::styled(m.month.clone(), Style::default().fg(MUTED))),
                cell_r(fmt_int(m.earned_sats), Style::default().fg(GREEN)),
                cell_r(fmt_int(m.spent_sats), Style::default().fg(RED)),
                cell_r(fmt_int(m.bought_sats), Style::default().fg(ACCENT)),
                cell_r(fmt_int(m.sold_sats), Style::default().fg(ACCENT)),
                cell_r(
                    format!(
                        "{}{}",
                        if m.velocity_sats >= 0 { "+" } else { "" },
                        fmt_int(m.velocity_sats)
                    ),
                    Style::default().fg(vcolor).add_modifier(Modifier::BOLD),
                ),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(8),
            Constraint::Length(12),
            Constraint::Length(11),
            Constraint::Length(12),
            Constraint::Length(11),
            Constraint::Length(14),
        ],
    )
    .header(hdr(&[
        ("Mês", false),
        ("Ganhos", true),
        ("Gastos", true),
        ("Compras", true),
        ("Vendas", true),
        ("Velocidade", true),
    ]))
    .block(panel_block("Sats ganhos & gastos · stack velocity (sats)"));
    f.render_widget(table, area);
}

pub(super) fn draw_reports_evolution(f: &mut Frame, app: &mut App, area: Rect) {
    let n = app.evo_months.max(2);
    let series = report::monthly_series(app.conn, &app.report_month, n).unwrap_or_default();
    let known: Vec<(usize, i64)> = series
        .iter()
        .enumerate()
        .filter(|(_, r)| r.value_cents >= 0)
        .map(|(i, r)| (i, r.value_cents))
        .collect();
    let hide = app.hide_values;
    let chunks = Layout::vertical([Constraint::Min(8), Constraint::Length(4)]).split(area);
    let period_lbl = if n == 60 {
        "5 anos".to_string()
    } else {
        format!("{n} meses")
    };
    let mut title = format!("Patrimônio · evolução · {period_lbl} (R$)");
    if known.len() >= 2 {
        let first = known[0].1;
        let last = known[known.len() - 1].1;
        if first > 0 {
            let pct = (last as f64 / first as f64 - 1.0) * 100.0;
            title.push_str(&format!(" · {pct:+.1}%"));
        }
    }
    draw_wealth_chart(f, chunks[0], &title, &series, hide);

    let mut lines: Vec<Line> = Vec::new();
    if known.is_empty() {
        lines.push(Line::from(Span::styled(
            "sem dados no período — cadastre preços com price-import ou satofre price",
            Style::default().fg(MUTED),
        )));
    } else {
        let (min_i, min_c) = *known.iter().min_by_key(|(_, v)| *v).unwrap();
        let (max_i, max_c) = *known.iter().max_by_key(|(_, v)| *v).unwrap();
        let first_c = known[0].1;
        let last_c = known[known.len() - 1].1;
        let first_m = series.first().map(|r| month_short(&r.month)).unwrap_or_default();
        let last_m = series.last().map(|r| month_short(&r.month)).unwrap_or_default();
        lines.push(Line::from(vec![
            Span::styled("Período ", Style::default().fg(MUTED)),
            Span::styled(format!("{first_m} → {last_m}"), Style::default().fg(TEXT)),
            Span::styled(
                format!(" · {} de {} meses com dados", known.len(), n),
                Style::default().fg(DIM),
            ),
            Span::styled("   mín ", Style::default().fg(DIM)),
            Span::styled(v_brl(hide, min_c), Style::default().fg(TEXT)),
            Span::styled(
                format!(" ({})", month_short(&series[min_i].month)),
                Style::default().fg(MUTED),
            ),
            Span::styled("   máx ", Style::default().fg(DIM)),
            Span::styled(v_brl(hide, max_c), Style::default().fg(TEXT)),
            Span::styled(
                format!(" ({})", month_short(&series[max_i].month)),
                Style::default().fg(MUTED),
            ),
        ]));
        let mut l2: Vec<Span> = vec![Span::styled("Variação ", Style::default().fg(MUTED))];
        if known.len() >= 2 && first_c > 0 {
            let pct = (last_c as f64 / first_c as f64 - 1.0) * 100.0;
            let color = if pct >= 0.0 { GREEN } else { RED };
            l2.push(Span::styled(
                format!("{pct:+.1}%"),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ));
            l2.push(Span::styled(" no período", Style::default().fg(MUTED)));
            let avg = (known.iter().map(|(_, v)| *v as i128).sum::<i128>()
                / known.len() as i128) as i64;
            l2.push(Span::styled("   média ", Style::default().fg(DIM)));
            l2.push(Span::styled(v_brl(hide, avg), Style::default().fg(TEXT)));
            l2.push(Span::styled("   último ", Style::default().fg(DIM)));
            l2.push(Span::styled(v_brl(hide, last_c), Style::default().fg(TEXT)));
        } else {
            l2.push(Span::styled(v_brl(hide, last_c), Style::default().fg(TEXT)));
            l2.push(Span::styled(
                "  (1 mês com dados — cadastre mais preços para ver a variação)",
                Style::default().fg(DIM),
            ));
        }
        lines.push(Line::from(l2));
    }
    let stats_block = panel_block("resumo do período · t alterna 6 / 12 / 24 / 60 meses");
    let inner = stats_block.inner(chunks[1]);
    f.render_widget(stats_block, chunks[1]);
    f.render_widget(Paragraph::new(lines), inner);
}

