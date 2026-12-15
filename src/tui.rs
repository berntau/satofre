use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState, Tabs, Wrap};
use ratatui::{Frame, Terminal};
use rusqlite::Connection;

use crate::db;

struct App<'a> {
    conn: &'a Connection,
    tab: usize,
    sel: usize,
    offset: usize,
    accounts: Vec<db::AccountBalance>,
    txs: Vec<db::TxRow>,
    assets: Vec<db::AssetRow>,
    fixed: Vec<db::FixedRow>,
    price: Option<f64>,
}

impl<'a> App<'a> {
    fn new(conn: &'a Connection) -> Result<Self> {
        let mut a = Self {
            conn,
            tab: 0,
            sel: 0,
            offset: 0,
            accounts: vec![],
            txs: vec![],
            assets: vec![],
            fixed: vec![],
            price: None,
        };
        a.reload()?;
        Ok(a)
    }

    fn reload(&mut self) -> Result<()> {
        self.accounts = db::balances(self.conn)?;
        self.txs = db::transactions(self.conn)?;
        self.assets = db::assets(self.conn)?;
        self.fixed = db::fixed_expenses(self.conn)?;
        self.price = db::latest_price(self.conn, "9999-12-31")?;
        Ok(())
    }

    fn len(&self) -> usize {
        match self.tab {
            1 => self.txs.len(),
            2 => self.fixed.len(),
            3 => self.assets.len(),
            _ => self.accounts.len(),
        }
    }

    fn set_tab(&mut self, t: usize) {
        self.tab = t;
        self.sel = 0;
        self.offset = 0;
    }

    fn move_sel(&mut self, delta: isize) {
        let n = self.len();
        if n == 0 {
            return;
        }
        let cur = self.sel as isize + delta;
        self.sel = cur.clamp(0, n as isize - 1) as usize;
    }

    fn totals(&self) -> (i64, i64) {
        let mut fiat_cents = 0i64;
        let mut btc_sats = 0i64;
        for a in &self.accounts {
            if a.kind == "btc" {
                btc_sats += a.balance;
            } else if a.currency == "BRL" {
                fiat_cents += a.balance;
            }
        }
        if let Some(p) = self.price {
            let total_brl = fiat_cents as f64 / 100.0 + btc_sats as f64 / 1e8 * p;
            let total_sats = btc_sats + (fiat_cents as f64 / 100.0 / p * 1e8) as i64;
            (total_brl.round() as i64, total_sats)
        } else {
            (0, btc_sats)
        }
    }
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

pub fn run(conn: &mut Connection) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, SetTitle("satofre"))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(conn)?;
    let res = event_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|f| draw(f, app))?;
        if let Event::Key(k) = event::read()? {
            if k.kind == KeyEventKind::Release {
                continue;
            }
            match k.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                    app.set_tab((app.tab + 1) % 4)
                }
                KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                    app.set_tab((app.tab + 3) % 4)
                }
                KeyCode::Char('1') => app.set_tab(0),
                KeyCode::Char('2') => app.set_tab(1),
                KeyCode::Char('3') => app.set_tab(2),
                KeyCode::Char('4') => app.set_tab(3),
                KeyCode::Down | KeyCode::Char('j') => app.move_sel(1),
                KeyCode::Up | KeyCode::Char('k') => app.move_sel(-1),
                KeyCode::PageDown => app.move_sel(10),
                KeyCode::PageUp => app.move_sel(-10),
                KeyCode::Home => app.sel = 0,
                KeyCode::End => app.sel = app.len().saturating_sub(1),
                KeyCode::Char('r') => app.reload()?,
                _ => {}
            }
        }
    }
    Ok(())
}

fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .split(area);

    let titles = ["1 Resumo", "2 Transações", "3 Fixos", "4 Ativos"];
    let tabs = Tabs::new(titles.iter().map(|t| Line::from(*t)).collect::<Vec<_>>())
        .select(app.tab)
        .style(Style::default().fg(Color::Gray))
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL).title("SATOFRE · local · sats"));
    f.render_widget(tabs, chunks[0]);

    match app.tab {
        0 => draw_dashboard(f, app, chunks[1]),
        1 => draw_transactions(f, app, chunks[1]),
        2 => draw_fixed(f, app, chunks[1]),
        _ => draw_assets(f, app, chunks[1]),
    }

    let footer = Paragraph::new(Line::from(Span::styled(
        "q sair · Tab setas trocar aba · 1-4 abas · ↑↓ rolar · r recarregar",
        Style::default().fg(Color::DarkGray),
    )));
    f.render_widget(footer, chunks[2]);
}

fn draw_dashboard(f: &mut Frame, app: &mut App, area: Rect) {
    let (total_brl, total_sats) = app.totals();
    let cols = Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).split(area);

    let rows: Vec<Row> = app
        .accounts
        .iter()
        .map(|a| {
            let color = if a.kind == "btc" { Color::Yellow } else { Color::Green };
            Row::new(vec![
                Cell::from(a.name.clone()),
                Cell::from(a.currency.clone()).style(Style::default().fg(Color::DarkGray)),
                Cell::from(db::fmt_amount(&a.kind, a.balance)).style(Style::default().fg(color)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Min(14),
            Constraint::Length(6),
            Constraint::Length(20),
        ],
    )
    .header(
        Row::new(vec!["Conta", "Moeda", "Saldo"])
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
    )
    .block(Block::default().borders(Borders::ALL).title("Contas"));
    f.render_widget(table, cols[0]);

    let price_line = match app.price {
        Some(p) => format!("BTC = R$ {:.2}", p),
        None => "BTC = (sem preço)".to_string(),
    };
    let summary = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("Patrimônio  ", Style::default().fg(Color::Gray)),
            Span::styled(
                db::fmt_brl(total_brl),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Em sats     ", Style::default().fg(Color::Gray)),
            Span::styled(
                format!("{total_sats} sats"),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(price_line, Style::default().fg(Color::DarkGray))),
        Line::from(""),
        Line::from(Span::styled(
            format!("{} lançamentos", app.txs.len()),
            Style::default().fg(Color::DarkGray),
        )),
    ];
    let p = Paragraph::new(summary)
        .block(Block::default().borders(Borders::ALL).title("Resumo"))
        .wrap(Wrap { trim: true });
    f.render_widget(p, cols[1]);
}

fn draw_transactions(f: &mut Frame, app: &mut App, area: Rect) {
    let visible = area.height.saturating_sub(3) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 0 && app.sel >= app.offset + visible {
        app.offset = app.sel + 1 - visible;
    }

    let header = Row::new(vec!["Data", "Descrição", "Categoria", "Valor", "Conta"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = app
        .txs
        .iter()
        .map(|t| {
            let style = if t.excluded {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default()
            };
            let val_color = if t.amount < 0 { Color::Red } else { Color::Green };
            Row::new(vec![
                Cell::from(t.date.clone()),
                Cell::from(trunc(&t.description, 34)),
                Cell::from(t.category.clone()),
                Cell::from(db::fmt_amount(&t.kind, t.amount)).style(Style::default().fg(val_color)),
                Cell::from(t.account.clone()),
            ])
            .style(style)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(11),
            Constraint::Min(30),
            Constraint::Length(16),
            Constraint::Length(16),
            Constraint::Length(14),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!("Transações ({})", app.txs.len())),
    )
    .row_highlight_style(
        Style::default()
            .bg(Color::Rgb(40, 40, 60))
            .add_modifier(Modifier::BOLD),
    );

    let sel = if app.txs.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

fn draw_fixed(f: &mut Frame, app: &mut App, area: Rect) {
    if app.fixed.is_empty() {
        let p = Paragraph::new("Nenhuma despesa fixa cadastrada ainda.")
            .block(Block::default().borders(Borders::ALL).title("Fixos"))
            .wrap(Wrap { trim: true });
        f.render_widget(p, area);
        return;
    }
    let rows: Vec<Row> = app
        .fixed
        .iter()
        .map(|x| {
            Row::new(vec![
                Cell::from(x.name.clone()),
                Cell::from(format!("dia {}", x.day)),
                Cell::from(db::fmt_brl(x.amount_cents)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Min(20),
            Constraint::Length(10),
            Constraint::Length(16),
        ],
    )
    .header(Row::new(vec!["Nome", "Dia", "Valor"]).style(Style::default().fg(Color::Cyan)))
    .block(Block::default().borders(Borders::ALL).title("Fixos"));
    f.render_widget(table, area);
}

fn draw_assets(f: &mut Frame, app: &mut App, area: Rect) {
    if app.assets.is_empty() {
        let p = Paragraph::new("Nenhum ativo cadastrado ainda.")
            .block(Block::default().borders(Borders::ALL).title("Ativos"))
            .wrap(Wrap { trim: true });
        f.render_widget(p, area);
        return;
    }
    let rows: Vec<Row> = app
        .assets
        .iter()
        .map(|a| {
            Row::new(vec![
                Cell::from(a.name.clone()),
                Cell::from(a.kind.clone()),
                Cell::from(format!("{:.8}", a.quantity)),
                Cell::from(format!("{} {:.2}", a.currency, a.price)),
                Cell::from(format!("{} {:.2}", a.currency, a.quantity * a.price)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Min(14),
            Constraint::Length(10),
            Constraint::Length(16),
            Constraint::Length(14),
            Constraint::Length(14),
        ],
    )
    .header(
        Row::new(vec!["Ativo", "Tipo", "Qtd", "Preço", "Valor"]).style(Style::default().fg(Color::Cyan)),
    )
    .block(Block::default().borders(Borders::ALL).title("Ativos"));
    f.render_widget(table, area);
}
