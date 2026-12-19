use crate::tui::*;
use crate::tui::theme::*;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Padding, Paragraph,
};
use ratatui::Frame;

pub(super) fn home_logo_line(line: &str) -> Line<'static> {
    let total = line.chars().count().max(1) as f64;
    let spans: Vec<Span> = line
        .chars()
        .enumerate()
        .map(|(i, ch)| {
            let t = (i as f64 / (total - 1.0).max(1.0)).clamp(0.0, 1.0);
            // gradiente: laranja claro (esquerda) → laranja bitcoin (direita)
            let r = (255.0 + (247.0 - 255.0) * t).round() as u8;
            let g = (205.0 + (147.0 - 205.0) * t).round() as u8;
            let b = (120.0 + (26.0 - 120.0) * t).round() as u8;
            Span::styled(
                ch.to_string(),
                Style::default()
                    .fg(Color::Rgb(r, g, b))
                    .add_modifier(Modifier::BOLD),
            )
        })
        .collect();
    Line::from(spans)
}

pub(super) fn home_menu_line(
    icon: &str,
    label: &str,
    key: &str,
    selected: bool,
    width: usize,
) -> Line<'static> {
    let used = 2 + 1 + 2 + label.chars().count() + key.chars().count() + 2;
    let gap = width.saturating_sub(used).max(1);
    let label_style = if selected {
        Style::default().fg(TEXT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(MUTED)
    };
    let lead = if selected {
        Span::styled(
            "▌ ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw("  ")
    };
    Line::from(vec![
        lead,
        Span::styled(
            icon.to_string(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(label.to_string(), label_style),
        Span::raw(" ".repeat(gap)),
        Span::styled(
            key.to_string(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
    ])
}

pub(super) fn draw_home(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Block::default().style(Style::default().bg(BG).fg(TEXT)), area);
    let items: [(&str, &str, &str); 10] = [
        (ICON_RESUMO, "Resumo", "1"),
        (ICON_TX, "Transações", "2"),
        (ICON_FIXOS, "Fixos", "3"),
        (ICON_ATIVOS, "Ativos", "4"),
        (ICON_PRECO, "Preço Médio", "5"),
        (ICON_RELATORIOS, "Relatórios", "6"),
        (ICON_EXPORT, "Exportar backup", "b"),
        (ICON_IMPORT, "Importar backup", "i"),
        (ICON_HELP, "Ajuda", "?"),
        (ICON_QUIT, "Sair", "q"),
    ];
    let show_logo = area.width >= 70 && area.height >= 24;
    let logo_h: u16 = if show_logo { 6 } else { 1 };
    let block_h: u16 = logo_h + 1 + 2 + 10 + 2 + 1;
    let v = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(block_h),
        Constraint::Min(0),
    ])
    .split(area);
    let mut y = v[1].y;

    if show_logo {
        for line in LOGO_LINES.iter() {
            f.render_widget(
                Paragraph::new(home_logo_line(line)).alignment(Alignment::Center),
                Rect::new(area.x, y, area.width, 1),
            );
            y += 1;
        }
    } else {
        let brand = Line::from(vec![
            Span::styled(
                "₿ ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "satofre",
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
        ]);
        f.render_widget(
            Paragraph::new(brand).alignment(Alignment::Center),
            Rect::new(area.x, y, area.width, 1),
        );
        y += 1;
    }
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "finanças pessoais em sats",
            Style::default().fg(MUTED),
        )))
        .alignment(Alignment::Center),
        Rect::new(area.x, y, area.width, 1),
    );
    y += 1 + 2;

    let menu_w = area.width.saturating_sub(4).min(46).max(24);
    let menu_x = area.x + (area.width.saturating_sub(menu_w)) / 2;
    for (i, (icon, label, key)) in items.iter().enumerate() {
        let row_y = y + i as u16;
        let row = Rect::new(menu_x, row_y, menu_w, 1);
        app.home_hits.push(Rect::new(
            menu_x.saturating_sub(2),
            row_y,
            menu_w + 4,
            1,
        ));
        let selected = i == app.home_sel;
        let p = Paragraph::new(home_menu_line(icon, label, key, selected, menu_w as usize));
        let p = if selected {
            p.style(Style::default().bg(SELBG))
        } else {
            p
        };
        f.render_widget(p, row);
    }
    y += 10 + 2;

    let mut status: Vec<Span> = vec![
        Span::styled(
            format!("{ICON_BOLT} "),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("satofre v{}", env!("CARGO_PKG_VERSION")),
            Style::default().fg(MUTED),
        ),
        Span::styled("  ·  ", Style::default().fg(DIM)),
        Span::styled(
            format!("{} transações", app.txs.len()),
            Style::default().fg(MUTED),
        ),
        Span::styled("  ·  ", Style::default().fg(DIM)),
    ];
    if app.mcp_running {
        status.push(Span::styled(
            format!("MCP ● on :{}", app.mcp_port),
            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
        ));
    } else {
        status.push(Span::styled(
            "MCP ○ off (m)".to_string(),
            Style::default().fg(DIM),
        ));
    }
    if app.hide_values {
        status.push(Span::styled(
            "  ·  ● oculto",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    }
    f.render_widget(
        Paragraph::new(Line::from(status)).alignment(Alignment::Center),
        Rect::new(area.x, y, area.width, 1),
    );
    if let Some(m) = &app.message {
        let msg_area = Rect {
            x: area.x,
            y: area.y + area.height.saturating_sub(1),
            width: area.width,
            height: 1,
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                trunc(m, area.width.saturating_sub(4) as usize),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )))
            .alignment(Alignment::Center),
            msg_area,
        );
    }
}

pub(super) fn draw_sidebar(f: &mut Frame, app: &mut App, area: Rect) {
    let border_col = if app.focus == Focus::Sidebar {
        ACCENT
    } else {
        BORDER
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_col))
        .style(Style::default().bg(PANEL).fg(TEXT))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height < 5 || inner.width < 10 {
        return;
    }
    let chunks = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(7),
        Constraint::Min(0),
        Constraint::Length(4),
    ])
    .split(inner);

    // marca (mesmo estilo do topo: ₿ laranja + satofre em negrito)
    let brand = vec![
        Line::from(vec![
            Span::styled(
                "₿ ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "satofre",
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(Span::styled("finanças em sats", Style::default().fg(DIM))),
    ];
    f.render_widget(Paragraph::new(brand), chunks[0]);

    let sep = "─".repeat(inner.width as usize);
    f.render_widget(
        Paragraph::new(Span::styled(sep.clone(), Style::default().fg(BORDER))),
        chunks[1],
    );
    f.render_widget(
        Paragraph::new(Span::styled(
            trunc(" navegação", inner.width as usize),
            Style::default().fg(DIM).add_modifier(Modifier::BOLD),
        )),
        chunks[2],
    );

    // menu vertical: 0 Início + 6 abas com ícones (estilo LazyVim)
    let names = [
        (ICON_HOME, "Início"),
        (TAB_ICONS[0], "Resumo"),
        (TAB_ICONS[1], "Transações"),
        (TAB_ICONS[2], "Fixos"),
        (TAB_ICONS[3], "Ativos"),
        (TAB_ICONS[4], "Preço Médio"),
        (TAB_ICONS[5], "Relatórios"),
    ];
    for (menu_idx, (icon, name)) in names.iter().enumerate() {
        let y = chunks[3].y + menu_idx as u16;
        // clique em qualquer ponto da linha (inclusive borda/padding)
        let full_row = Rect::new(area.x, y, area.width, 1);
        if menu_idx == 0 {
            app.home_hit = Some(full_row);
        } else {
            app.tab_hits.push(full_row);
        }
        let row = Rect::new(inner.x, y, inner.width, 1);
        let active = menu_idx > 0 && menu_idx - 1 == app.tab;
        if active {
            let label = format!(" {} {} {}", menu_idx, icon, name);
            let padded = format!("{:<width$}", label, width = inner.width as usize);
            f.render_widget(
                Paragraph::new(Span::styled(
                    padded,
                    Style::default()
                        .bg(ACCENT)
                        .fg(BG)
                        .add_modifier(Modifier::BOLD),
                )),
                row,
            );
        } else {
            let line = Line::from(vec![
                Span::styled(format!(" {} ", menu_idx), Style::default().fg(DIM)),
                Span::styled(format!("{icon} "), Style::default().fg(MUTED)),
                Span::styled(*name, Style::default().fg(MUTED)),
            ]);
            f.render_widget(Paragraph::new(line), row);
        }
    }

    // rodapé da lateral: privacidade, MCP e versão
    let status_h = chunks[5].height as usize;
    let mut status: Vec<Line> = vec![Line::from(Span::styled(
        "─".repeat(inner.width as usize),
        Style::default().fg(BORDER),
    ))];
    if status_h >= 4 {
        if app.hide_values {
            status.push(Line::from(Span::styled(
                " ● oculto",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )));
        } else {
            status.push(Line::from(""));
        }
        if app.mcp_running {
            status.push(Line::from(Span::styled(
                trunc(&format!(" MCP ● on :{}", app.mcp_port), inner.width as usize),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            )));
        } else {
            status.push(Line::from(Span::styled(
                " MCP ○ off (m)",
                Style::default().fg(DIM),
            )));
        }
        status.push(Line::from(Span::styled(
            format!(" v{}", env!("CARGO_PKG_VERSION")),
            Style::default().fg(DIM),
        )));
    } else if status_h >= 2 {
        let txt = if app.mcp_running {
            format!(" MCP ● on :{}", app.mcp_port)
        } else {
            " MCP ○ off (m)".to_string()
        };
        status.push(Line::from(Span::styled(
            trunc(&txt, inner.width as usize),
            Style::default().fg(DIM),
        )));
    }
    f.render_widget(Paragraph::new(status), chunks[5]);
}

pub(super) fn footer_hints(app: &App) -> &'static str {
    match &app.mode {
        Mode::Normal if app.sidebar_visible && app.focus == Focus::Sidebar => {
            "↑↓/j k muda de aba · Enter/→/Tab abre a aba à direita · 1–6 direto · o ocultar · m MCP · A agente"
        }
        Mode::Normal if !app.sidebar_visible && app.tab == 0 => {
            "n nova conta · a nova transação · ↑↓ contas · o ocultar · m MCP · A agente · Tab abas"
        }
        Mode::Normal if !app.sidebar_visible && app.tab == 2 => {
            "a nova fixa · e editar · d excluir · Enter/p pagar·desfazer · [ ] mês · Tab abas"
        }
        Mode::Normal if !app.sidebar_visible && app.tab == 3 => {
            "a novo ativo · e editar · p preço · d excluir · Tab abas"
        }
        Mode::Normal if !app.sidebar_visible && app.tab == 5 => {
            "h l ← → · PgUp/PgDn páginas · [ ] mês · Tab abas"
        }
        Mode::Normal if app.tab == 0 => {
            "n nova conta · a nova transação · ↑↓ contas · o ocultar · m MCP · A agente · Tab menu"
        }
        Mode::Normal if app.tab == 1 => {
            "a nova · e/Enter editar · d excluir · / buscar · f conta · c categoria · x limpar"
        }
        Mode::Normal if app.tab == 2 => {
            "a nova fixa · e editar · d excluir · Enter/p pagar·desfazer · [ ] mês · Tab menu"
        }
        Mode::Normal if app.tab == 3 => {
            "a novo ativo · e editar · p preço · d excluir · Tab menu"
        }
        Mode::Normal if app.tab == 4 && app.profile_open.is_some() => {
            "a nova linha · e editar · d excluir · [ ] ano · Esc/← perfis"
        }
        Mode::Normal if app.tab == 4 => {
            "a novo perfil · e renomear · d excluir · Enter/→ abrir perfil"
        }
        Mode::Normal if app.tab == 5 && app.report_page == 5 => {
            "h l ← → páginas · ↑↓ indicador · t período do gráfico · u atualizar mercado · Tab menu"
        }
        Mode::Normal if app.tab == 5 && app.report_page == 1 => {
            "h l ← → · PgUp/PgDn páginas · t período · [ ] mês · Tab menu"
        }
        Mode::Normal if app.tab == 5 => {
            "h l ← → · PgUp/PgDn páginas · [ ] mês · Tab menu"
        }
        Mode::Normal => {
            if app.sidebar_visible {
                "Tab menu · ↑↓ rolar · r recarregar · m MCP · A agente"
            } else {
                "Tab abas · ↑↓ rolar · r recarregar · m MCP · A agente"
            }
        }
        Mode::Search => "digite para filtrar · Enter confirmar · Esc limpar · Ctrl+U apagar",
        Mode::BackupForm(_) | Mode::RestoreForm(_) => {
            "Tab/↑↓ campo · Ctrl+U limpar · Enter salvar · Esc cancelar"
        }
        Mode::ConfirmRestore { .. } => "s confirmar · n / Esc cancelar",
        _ => "Tab/↑↓ campos · ←→ opções · Ctrl+U limpar · Enter salvar · Esc cancelar",
    }
}

pub(super) fn help_key(k: &str, desc: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("  {:<15}", k),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(desc.to_string(), Style::default().fg(TEXT)),
    ])
}

pub(super) fn help_head(t: &str) -> Line<'static> {
    Line::from(Span::styled(
        t.to_string(),
        Style::default().fg(MUTED).add_modifier(Modifier::BOLD),
    ))
}

pub(super) fn help_plain(t: &str) -> Line<'static> {
    Line::from(Span::styled(format!("  {t}"), Style::default().fg(TEXT)))
}

pub(super) fn current_tab_help(app: &App) -> Vec<(&'static str, &'static str)> {
    match app.tab {
        0 => vec![
            ("n", "nova conta (fiat ou bitcoin)"),
            ("a", "nova transação"),
            ("j k ↑ ↓", "rolar contas"),
            ("o", "ocultar valores (privacidade)"),
        ],
        1 => vec![
            ("a", "nova transação"),
            ("e / Enter", "editar lançamento"),
            ("d", "excluir (transferência apaga as duas pernas)"),
            ("/", "buscar descrição, categoria ou conta"),
            ("f", "filtrar por conta (cicla)"),
            ("c", "filtrar por categoria (cicla)"),
            ("x / Esc", "limpar filtros"),
        ],
        2 => vec![
            ("a", "nova despesa fixa"),
            ("e", "editar"),
            ("d", "excluir"),
            ("Enter / p", "pagar o mês ou desfazer pagamento"),
            ("[ ]", "mês anterior / próximo"),
        ],
        3 => vec![
            ("a", "novo ativo"),
            ("e", "editar"),
            ("p", "atualizar preço"),
            ("d", "excluir"),
        ],
        4 => {
            if app.profile_open.is_some() {
                vec![
                    ("a", "nova linha (compra, venda ou posição inicial)"),
                    ("e", "editar linha"),
                    ("d", "excluir linha"),
                    ("[ ]", "ano anterior / próximo (tabela e resumo mensal)"),
                    ("Esc / h ←", "voltar aos perfis"),
                ]
            } else {
                vec![
                    ("a", "novo perfil"),
                    ("e", "renomear perfil"),
                    ("d", "excluir perfil"),
                    ("Enter / l →", "abrir perfil (linhas)"),
                ]
            }
        }
        5 => vec![
            ("h l ← →", "página anterior / próxima"),
            ("PgUp / PgDn", "página anterior / próxima"),
            ("[ ]", "mudar o mês dos relatórios"),
            ("t", "período do gráfico (Patrimônio e Indicadores)"),
            ("↑ ↓ / j k", "seleciona o indicador (em Indicadores)"),
            ("u", "atualizar preço, histórico e indicadores online agora"),
        ],
        _ => vec![],
    }
}

pub(super) fn draw_help(f: &mut Frame, app: &mut App) {
    let full = f.area();
    let w = full.width.saturating_sub(4).min(116);
    let h = full.height.saturating_sub(2).min(34);
    let area = centered_rect(full, w, h);
    // fundo limpo atrás do modal (cobre menu lateral e conteúdo)
    f.render_widget(Clear, full);
    f.render_widget(Block::default().style(Style::default().bg(BG).fg(TEXT)), full);
    f.render_widget(Clear, area);
    let block = panel_block("Ajuda · atalhos");
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height < 3 {
        return;
    }
    let body_h = inner.height - 1;
    let body_area = Rect {
        height: body_h,
        ..inner
    };
    let cols = Layout::horizontal([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(body_area);
    let tab_name = [
        "Resumo",
        "Transações",
        "Fixos",
        "Ativos",
        "Preço Médio",
        "Relatórios",
    ][app.tab.min(5)];
    let mut left: Vec<Line> = Vec::new();
    left.push(help_head("Navegação"));
    left.push(help_key("0", "tela inicial (dashboard)"));
    left.push(help_key("1–6", "ir direto para a aba"));
    left.push(help_key("b", "exportar backup (.satofre) p/ pendrive"));
    left.push(help_key("i", "importar backup (.satofre) de outro PC"));
    left.push(help_key("Tab/Shift+Tab", "alterna foco: menu ↔ conteúdo"));
    left.push(help_key("Enter / l →", "no menu: abre a aba à direita"));
    left.push(help_key("h / l / ← →", "←/h volta ao menu; Relatórios: página"));
    left.push(help_key("j k ↑ ↓", "no menu: aba; no conteúdo: seleção"));
    left.push(help_key("Esc", "volta ao menu (ou limpa filtro/perfil)"));
    left.push(help_key("g / G", "primeiro / último"));
    left.push(help_key("Home / End", "primeiro / último"));
    left.push(help_key("PgUp / PgDn", "página (lista ou Relatórios)"));
    left.push(help_key("?", "esta ajuda"));
    left.push(help_key("r", "recarregar do banco"));
    left.push(help_key("o", "modo privacidade (oculta patrimônio)"));
    left.push(help_key("m", "ligar / desligar MCP"));
    left.push(help_key("A", "pedir ao agente (Claude, via MCP)"));
    left.push(help_key("q / Ctrl+C", "sair"));
    if !app.home {
        left.push(Line::from(""));
        left.push(help_head(&format!("Aba atual · {tab_name}")));
        for (k, d) in current_tab_help(app) {
            left.push(help_key(k, d));
        }
    }

    let mut right: Vec<Line> = Vec::new();
    right.push(help_head("Transações"));
    right.push(help_plain("a nova · e/Enter editar · d excluir"));
    right.push(help_plain("/ buscar · f conta · c categoria · x limpar"));
    right.push(help_head("Fixos"));
    right.push(help_plain("a nova · e editar · d excluir"));
    right.push(help_plain("Enter/p pagar ou desfazer · [ ] mês"));
    right.push(help_head("Ativos"));
    right.push(help_plain("a novo · e editar · p preço · d excluir"));
    right.push(help_head("Preço Médio"));
    right.push(help_plain("a novo · e renomear · d excluir · Enter abrir"));
    right.push(help_plain("no perfil: a linha · e editar · d excluir · Esc volta"));
    right.push(help_head("Relatórios"));
    right.push(help_plain("h l ← → / PgUp/PgDn trocam a página"));
    right.push(help_plain("[ ] muda o mês · Patrimônio: t alterna 6/12/24/60 meses"));
    right.push(help_head("Formulários"));
    right.push(help_plain("Tab/↑↓ campo · ←→ opções · espaço alterna"));
    right.push(help_plain("Ctrl+U limpa o campo · Enter salva · Esc cancela"));
    right.push(help_head("Tela inicial (0)"));
    right.push(help_plain("j/k ou ↑↓ escolhe · Enter/→ abre · 1–6 · b/i backup"));
    right.push(help_plain("? · o · m · r · q também funcionam"));
    right.push(help_head("Mouse"));
    right.push(help_plain("clique no menu lateral (abre a aba) ou nas linhas/páginas"));
    right.push(help_plain("roda do mouse rola as listas"));
    right.push(help_head("Confirmação de exclusão"));
    right.push(help_plain("s ou Enter exclui · n ou Esc cancela"));

    let visible = body_h as usize;
    if inner.width < 100 {
        // terminal estreito: uma coluna com rolagem vertical
        let mut all = left;
        all.push(Line::from(""));
        all.extend(right);
        let max_scroll = all.len().saturating_sub(visible);
        if app.help_scroll > max_scroll {
            app.help_scroll = max_scroll;
        }
        f.render_widget(
            Paragraph::new(all).scroll((app.help_scroll as u16, 0)),
            body_area,
        );
    } else {
        let max_lines = left.len().max(right.len());
        let max_scroll = max_lines.saturating_sub(visible);
        if app.help_scroll > max_scroll {
            app.help_scroll = max_scroll;
        }
        let scroll = app.help_scroll as u16;
        f.render_widget(Paragraph::new(left).scroll((scroll, 0)), cols[0]);
        f.render_widget(Paragraph::new(right).scroll((scroll, 0)), cols[1]);
    }
    let hint_area = Rect {
        x: inner.x,
        y: inner.y + inner.height - 1,
        width: inner.width,
        height: 1,
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "j/k rolar · ? ou Esc fechar",
            Style::default().fg(DIM),
        )))
        .alignment(Alignment::Right),
        hint_area,
    );
}

