use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};
use ratatui::Frame;

mod shell;
mod dashboard;
mod charts;
mod transactions;
mod fixed;
mod assets;
mod profiles;
mod reports;
mod forms;

pub(crate) use reports::CHART_PERIODS;
use shell::*;
use dashboard::*;
use transactions::*;
use fixed::*;
use assets::*;
use profiles::*;
use reports::*;
use forms::*;

pub(super) fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.tab_hits.clear();
    app.page_hits.clear();
    app.home_hits.clear();
    app.home_hit = None;
    app.list_area = None;
    f.render_widget(Block::default().style(Style::default().bg(BG).fg(TEXT)), area);

    if app.home {
        app.sidebar_visible = false;
        draw_home(f, app, area);
        draw_modals(f, app);
        if app.show_help {
            draw_help(f, app);
        }
        return;
    }

    let sw = sidebar_width(area.width);
    app.sidebar_visible = sw > 0;
    if sw == 0 {
        app.focus = Focus::Main;
    }
    let main_area = if sw > 0 {
        draw_sidebar(f, app, Rect::new(area.x, area.y, sw, area.height));
        Rect::new(
            area.x + sw,
            area.y,
            area.width.saturating_sub(sw),
            area.height,
        )
    } else {
        area
    };

    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .split(main_area);

    let tab_names = ["Resumo", "Transações", "Fixos", "Ativos", "Preço Médio", "Relatórios"];

    if sw > 0 {
        // ---------- barra superior (modo lateral): caminho + badges
        let name_style = if app.focus == Focus::Sidebar {
            Style::default().fg(MUTED).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        };
        let icon_style = if app.focus == Focus::Sidebar {
            Style::default().fg(MUTED)
        } else {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        };
        let bar_style = if app.focus == Focus::Sidebar {
            Style::default().fg(BORDER)
        } else {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        };
        let left = Line::from(vec![
            Span::raw(" "),
            Span::styled("▌ ", bar_style),
            Span::styled(format!("{} ", TAB_ICONS[app.tab.min(5)]), icon_style),
            Span::styled(
                tab_names[app.tab.min(5)].to_uppercase(),
                name_style,
            ),
        ]);
        f.render_widget(Paragraph::new(left), chunks[0]);
        // faixa de cotações à direita (estilo painel do topo): BTC/BRL + variação, USD/BRL, BTC/USD
        let mut right: Vec<Span> = Vec::new();
        if let Some(p) = app.price {
            right.push(Span::styled("BTC/BRL ", Style::default().fg(MUTED)));
            right.push(Span::styled(
                db::fmt_brl((p * 100.0).round() as i64).replace("R$ ", "R$ "),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ));
            if let Some(chg) = price_change_pct(app.conn) {
                let color = if chg >= 0.0 { GREEN } else { RED };
                right.push(Span::styled(
                    format!(" {:+.2}%", chg).replace('.', ","),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ));
            }
            if let Some(fx) = report::fx_rate(app.conn, "USD").filter(|r| *r > 0.0) {
                right.push(Span::styled("  ·  USD/BRL ", Style::default().fg(MUTED)));
                right.push(Span::styled(
                    format!("R$ {:.2}", fx).replace('.', ","),
                    Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
                ));
                if chunks[0].width >= 94 {
                    let usd = crate::market::get(app.conn, "btc_usd")
                        .map(|r| r.value)
                        .unwrap_or(p / fx);
                    let usd_cents = (usd * 100.0).round() as i64;
                    right.push(Span::styled("  ·  BTC/USD ", Style::default().fg(MUTED)));
                    right.push(Span::styled(
                        db::fmt_brl(usd_cents).replace("R$", "US$"),
                        Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
                    ));
                }
            }
            right.push(Span::raw(" "));
            f.render_widget(
                Paragraph::new(Line::from(right)).alignment(Alignment::Right),
                chunks[0],
            );
        }
    } else {
        // ---------- barra superior (terminal estreito): marca + abas horizontais
        let names = [
            ("1", "Resumo"),
            ("2", "Transações"),
            ("3", "Fixos"),
            ("4", "Ativos"),
            ("5", "Preço Médio"),
            ("6", "Relatórios"),
        ];
        let mut spans: Vec<Span> = vec![
            Span::raw(" "),
            Span::styled("₿ ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled("satofre", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
            Span::raw("  "),
        ];
        let mut cursor_x = chunks[0].x
            + spans
                .iter()
                .map(|sp| sp.width() as u16)
                .sum::<u16>();
        for (i, (k, name)) in names.iter().enumerate() {
            let label = format!(" {k} {name} ");
            let w = label.chars().count() as u16;
            app.tab_hits
                .push(Rect::new(cursor_x, chunks[0].y, w, 1));
            cursor_x = cursor_x.saturating_add(w + 1);
            if i == app.tab {
                spans.push(Span::styled(
                    label,
                    Style::default().bg(ACCENT).fg(BG).add_modifier(Modifier::BOLD),
                ));
            } else {
                spans.push(Span::styled(label, Style::default().fg(MUTED)));
            }
            spans.push(Span::raw(" "));
        }
        if app.hide_values {
            spans.push(Span::styled(
                " ● oculto ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
        }
        if app.mcp_running {
            spans.push(Span::styled(
                format!("  MCP ● on :{} ", app.mcp_port),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                "  MCP ○ off (m) ".to_string(),
                Style::default().fg(DIM),
            ));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), chunks[0]);
    }

    let body = Rect {
        x: chunks[1].x + 1,
        y: chunks[1].y,
        width: chunks[1].width.saturating_sub(2),
        height: chunks[1].height.saturating_sub(1),
    };
    match app.tab {
        0 => draw_dashboard(f, app, body),
        1 => draw_transactions(f, app, body),
        2 => draw_fixed(f, app, body),
        3 => draw_assets(f, app, body),
        4 => draw_profiles(f, app, body),
        _ => draw_reports(f, app, body),
    }

    draw_modals(f, app);

    if app.show_help {
        draw_help(f, app);
        f.render_widget(Paragraph::new(""), chunks[2]);
        return;
    }

    // ---------- rodapé: dicas contextuais à esquerda; mensagem + ? ajuda à direita
    let is_normal = matches!(app.mode, Mode::Normal);
    let help = footer_hints(app);
    let total_w = chunks[2].width as usize;
    let mut right_spans: Vec<Span> = Vec::new();
    let mut right_w = 0usize;
    if let Some(m) = &app.message {
        let max_msg = total_w.saturating_sub(20).max(16);
        let msg = trunc(m, max_msg);
        right_w += msg.chars().count();
        right_spans.push(Span::styled(
            msg,
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    }
    if is_normal {
        if !right_spans.is_empty() {
            right_spans.push(Span::styled("  ·  ", Style::default().fg(DIM)));
            right_w += 5;
        }
        right_spans.push(Span::styled("? ajuda", Style::default().fg(MUTED)));
        right_w += 7;
    }
    let avail_left = total_w
        .saturating_sub(right_w + if right_w > 0 { 2 } else { 0 } + 1)
        .max(8);
    let help_txt = if help.chars().count() > avail_left {
        trunc(help, avail_left)
    } else {
        help.to_string()
    };
    let left_spans: Vec<Span> = vec![
        Span::raw(" "),
        Span::styled(help_txt, Style::default().fg(DIM)),
    ];
    f.render_widget(Paragraph::new(Line::from(left_spans)), chunks[2]);
    if !right_spans.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(right_spans)).alignment(Alignment::Right),
            chunks[2],
        );
    }
}

fn draw_modals(f: &mut Frame, app: &App) {
    match &app.mode {
        Mode::TxForm(fm) => draw_tx_form(f, app, fm),
        Mode::AccForm(fm) => draw_acc_form(f, fm),
        Mode::FixedForm(fm) => draw_fixed_form(f, app, fm),
        Mode::AssetForm(fm) => draw_asset_form(f, app, fm),
        Mode::ProfileForm(fm) => draw_profile_form(f, fm),
        Mode::LineForm(fm) => draw_line_form(f, fm),
        Mode::BackupForm(fm) => draw_backup_form(f, app, fm),
        Mode::RestoreForm(fm) => draw_restore_form(f, fm),
        Mode::ConfirmRestore { file, .. } => draw_confirm_restore(f, file),
        Mode::ConfirmDelete { label, .. } => {
            let area = centered_rect(f.area(), 62, 7);
            f.render_widget(Clear, area);
            let block = panel_block("Confirmar exclusão");
            let inner = block.inner(area);
            f.render_widget(block, area);
            let txt = vec![
                Line::from(Span::styled(label.clone(), Style::default().fg(TEXT))),
                Line::from(""),
                Line::from(vec![
                    Span::styled(" s ", Style::default().bg(RED).fg(BG).add_modifier(Modifier::BOLD)),
                    Span::styled(" excluir      ", Style::default().fg(MUTED)),
                    Span::styled(" n / Esc ", Style::default().bg(SELBG).fg(TEXT)),
                    Span::styled(" cancelar", Style::default().fg(MUTED)),
                ]),
            ];
            f.render_widget(Paragraph::new(txt).wrap(Wrap { trim: true }), inner);
        }
        _ => {}
    }
}
