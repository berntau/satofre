use anyhow::Result;
use chrono::{Local, Months, NaiveDate};
use std::collections::HashMap;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Tabs, Wrap};
use ratatui::{Frame, Terminal};
use rusqlite::Connection;

use crate::db;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TxKind {
    Expense,
    Income,
    Transfer,
}

impl TxKind {
    fn label(self) -> &'static str {
        match self {
            TxKind::Expense => "Despesa",
            TxKind::Income => "Receita",
            TxKind::Transfer => "Transferência",
        }
    }
    fn shift(self, d: i32) -> TxKind {
        let arr = [TxKind::Expense, TxKind::Income, TxKind::Transfer];
        let i = arr.iter().position(|x| *x == self).unwrap_or(0) as i32;
        arr[((i + d).rem_euclid(3)) as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Date,
    Description,
    Kind,
    Amount,
    Account,
    ToAccount,
    ToAmount,
    Category,
    Excluded,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Field::Date => "Data",
            Field::Description => "Descrição",
            Field::Kind => "Tipo",
            Field::Amount => "Valor",
            Field::Account => "Conta",
            Field::ToAccount => "Conta destino",
            Field::ToAmount => "Valor destino",
            Field::Category => "Categoria",
            Field::Excluded => "Excluído",
        }
    }
    fn is_text(self) -> bool {
        matches!(
            self,
            Field::Date | Field::Description | Field::Amount | Field::ToAmount | Field::Category
        )
    }
}

struct TxForm {
    editing_id: Option<i64>,
    fixed_link: Option<(i64, String)>,
    kind: TxKind,
    date: String,
    description: String,
    amount: String,
    acc_idx: usize,
    to_acc_idx: usize,
    to_amount: String,
    category: String,
    excluded: bool,
    focus: usize,
    error: Option<String>,
}

impl TxForm {
    fn active(&self) -> Vec<Field> {
        let mut v = vec![
            Field::Date,
            Field::Description,
            Field::Kind,
            Field::Amount,
            Field::Account,
        ];
        if self.kind == TxKind::Transfer {
            v.push(Field::ToAccount);
            v.push(Field::ToAmount);
        }
        v.push(Field::Category);
        v.push(Field::Excluded);
        v
    }
    fn focused(&self) -> Field {
        let a = self.active();
        a[self.focus.min(a.len() - 1)]
    }
}

struct AccForm {
    name: String,
    kind_btc: bool,
    currency: String,
    focus: usize,
    error: Option<String>,
}

struct FixedForm {
    editing_id: Option<i64>,
    name: String,
    amount: String,
    day: String,
    acc_idx: usize,
    category: String,
    enabled: bool,
    focus: usize,
    error: Option<String>,
}

#[derive(Clone)]
enum DeleteAction {
    Tx { id: i64, pair_id: Option<i64> },
    Fixed { id: i64 },
    Unlink { tx_id: i64 },
}

enum Mode {
    Normal,
    TxForm(Box<TxForm>),
    AccForm(AccForm),
    FixedForm(Box<FixedForm>),
    ConfirmDelete {
        label: String,
        action: DeleteAction,
    },
    Search,
}

struct App<'a> {
    conn: &'a Connection,
    tab: usize,
    sel: usize,
    offset: usize,
    accounts: Vec<db::AccountBalance>,
    accounts_lite: Vec<db::AccountLite>,
    categories: Vec<String>,
    txs: Vec<db::TxRow>,
    view: Vec<db::TxRow>,
    assets: Vec<db::AssetRow>,
    fixed: Vec<db::FixedRow>,
    fixed_paid: HashMap<i64, i64>,
    fixed_month: String,
    price: Option<f64>,
    mode: Mode,
    f_account: Option<i64>,
    f_category: Option<String>,
    f_search: String,
    message: Option<String>,
}

impl<'a> App<'a> {
    fn new(conn: &'a Connection) -> Result<Self> {
        let mut a = Self {
            conn,
            tab: 0,
            sel: 0,
            offset: 0,
            accounts: vec![],
            accounts_lite: vec![],
            categories: vec![],
            txs: vec![],
            view: vec![],
            assets: vec![],
            fixed: vec![],
            fixed_paid: HashMap::new(),
            fixed_month: Local::now().format("%Y-%m").to_string(),
            price: None,
            mode: Mode::Normal,
            f_account: None,
            f_category: None,
            f_search: String::new(),
            message: None,
        };
        a.reload()?;
        Ok(a)
    }

    fn reload(&mut self) -> Result<()> {
        self.accounts = db::balances(self.conn)?;
        self.accounts_lite = db::accounts_lite(self.conn)?;
        self.categories = db::category_names(self.conn)?;
        self.txs = db::transactions(self.conn)?;
        self.assets = db::assets(self.conn)?;
        self.fixed = db::fixed_expenses(self.conn)?;
        self.fixed_paid = db::fixed_paid_map(self.conn, &self.fixed_month)?;
        self.price = db::latest_price(self.conn, "9999-12-31")?;
        self.apply_filters();
        Ok(())
    }

    fn apply_filters(&mut self) {
        let q = self.f_search.to_lowercase();
        self.view = self
            .txs
            .iter()
            .filter(|t| {
                (self.f_account.is_none() || self.f_account == Some(t.account_id))
                    && (self.f_category.is_none()
                        || self.f_category.as_deref() == Some(t.category.as_str()))
                    && (q.is_empty()
                        || t.description.to_lowercase().contains(&q)
                        || t.category.to_lowercase().contains(&q)
                        || t.account.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        if self.sel >= self.view.len() {
            self.sel = self.view.len().saturating_sub(1);
        }
        self.offset = self.offset.min(self.sel);
    }

    fn has_filter(&self) -> bool {
        self.f_account.is_some() || self.f_category.is_some() || !self.f_search.is_empty()
    }

    fn len(&self) -> usize {
        match self.tab {
            1 => self.view.len(),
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

    fn default_acc_idx(&self) -> usize {
        0
    }

    fn new_tx_form(&self) -> TxForm {
        TxForm {
            editing_id: None,
            fixed_link: None,
            kind: TxKind::Expense,
            date: Local::now().format("%Y-%m-%d").to_string(),
            description: String::new(),
            amount: String::new(),
            acc_idx: self.default_acc_idx(),
            to_acc_idx: if self.accounts_lite.len() > 1 { 1 } else { 0 },
            to_amount: String::new(),
            category: String::new(),
            excluded: false,
            focus: 0,
            error: None,
        }
    }

    fn form_from_tx(&self, tx: &db::TxRow) -> TxForm {
        let mut f = self.new_tx_form();
        f.editing_id = Some(tx.id);
        f.fixed_link = match (tx.fixed_expense_id, tx.fixed_ref.clone()) {
            (Some(id), Some(r)) => Some((id, r)),
            _ => None,
        };
        f.date = tx.date.clone();
        f.description = tx.description.clone();
        f.category = tx.category.clone();
        f.excluded = tx.excluded;
        if let Some(pid) = tx.pair_id {
            let legs: Vec<&db::TxRow> = self.txs.iter().filter(|t| t.pair_id == Some(pid)).collect();
            let origin = legs.iter().find(|t| t.amount < 0).or_else(|| legs.first());
            let dest = legs.iter().find(|t| t.amount > 0);
            f.kind = TxKind::Transfer;
            if let Some(o) = origin {
                f.date = o.date.clone();
                f.description = o.description.clone();
                f.category = o.category.clone();
                f.excluded = o.excluded;
                f.acc_idx = self.acc_index_of(o.account_id);
                f.amount = fmt_input(o.amount.abs(), &o.kind);
            }
            if let Some(d) = dest {
                f.to_acc_idx = self.acc_index_of(d.account_id);
                f.to_amount = fmt_input(d.amount.abs(), &d.kind);
            }
        } else {
            f.kind = if tx.amount < 0 { TxKind::Expense } else { TxKind::Income };
            f.amount = fmt_input(tx.amount.abs(), &tx.kind);
            f.acc_idx = self.acc_index_of(tx.account_id);
        }
        f
    }

    fn new_fixed_form(&self) -> FixedForm {
        FixedForm {
            editing_id: None,
            name: String::new(),
            amount: String::new(),
            day: "5".into(),
            acc_idx: 0,
            category: String::new(),
            enabled: true,
            focus: 0,
            error: None,
        }
    }

    fn fixed_form_from(&self, f: &db::FixedRow) -> FixedForm {
        FixedForm {
            editing_id: Some(f.id),
            name: f.name.clone(),
            amount: fmt_input(f.amount, &f.account_kind),
            day: f.day.to_string(),
            acc_idx: self.acc_index_of(f.account_id),
            category: f.category_name.clone(),
            enabled: f.enabled,
            focus: 0,
            error: None,
        }
    }

    fn fixed_payment_form(&self, f: &db::FixedRow) -> TxForm {
        let mut tf = self.new_tx_form();
        tf.date = format!("{}-{:02}", self.fixed_month, f.day.clamp(1, 28));
        tf.description = f.name.clone();
        tf.kind = TxKind::Expense;
        tf.amount = fmt_input(f.amount, &f.account_kind);
        tf.acc_idx = self.acc_index_of(f.account_id);
        tf.category = f.category_name.clone();
        tf.fixed_link = Some((f.id, self.fixed_month.clone()));
        tf
    }

    fn acc_index_of(&self, account_id: i64) -> usize {
        self.accounts_lite
            .iter()
            .position(|a| a.id == account_id)
            .unwrap_or(0)
    }
}

fn fmt_input(units: i64, kind: &str) -> String {
    if kind == "btc" {
        format!("{:.8}", units as f64 / 1e8)
    } else {
        format!("{:.2}", units as f64 / 100.0)
    }
}

fn parse_amount(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', ".");
    let v: f64 = t.parse().ok()?;
    if v > 0.0 && v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn to_units(v: f64, kind: &str) -> i64 {
    if kind == "btc" {
        (v * 1e8).round() as i64
    } else {
        (v * 100.0).round() as i64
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

fn centered_rect(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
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
            if handle_key(app, k)? {
                break;
            }
        }
    }
    Ok(())
}

/// Retorna true se deve sair.
fn handle_key(app: &mut App, k: KeyEvent) -> Result<bool> {
    let mode = std::mem::replace(&mut app.mode, Mode::Normal);
    match mode {
        Mode::Normal => {
            let mut next = Mode::Normal;
            let mut quit = false;
            match k.code {
                KeyCode::Char('q') => quit = true,
                KeyCode::Esc => {
                    if app.has_filter() {
                        app.f_account = None;
                        app.f_category = None;
                        app.f_search.clear();
                        app.apply_filters();
                        app.message = Some("filtros limpos".into());
                    }
                }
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
                KeyCode::Char('r') => {
                    app.reload()?;
                    app.message = Some("recarregado".into());
                }
                KeyCode::Char('a') => {
                    if app.tab == 2 {
                        if app.accounts_lite.is_empty() {
                            app.message = Some("crie uma conta primeiro (tecla n)".into());
                        } else {
                            next = Mode::FixedForm(Box::new(app.new_fixed_form()));
                        }
                    } else if app.accounts_lite.is_empty() {
                        app.message = Some("crie uma conta primeiro (tecla n na aba Resumo)".into());
                    } else {
                        next = Mode::TxForm(Box::new(app.new_tx_form()));
                    }
                }
                KeyCode::Char('n') => {
                    next = Mode::AccForm(AccForm {
                        name: String::new(),
                        kind_btc: false,
                        currency: "BRL".into(),
                        focus: 0,
                        error: None,
                    });
                }
                KeyCode::Char('[') if app.tab == 2 => {
                    app.fixed_month = shift_month(&app.fixed_month, -1);
                    app.fixed_paid = db::fixed_paid_map(app.conn, &app.fixed_month)?;
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char(']') if app.tab == 2 => {
                    app.fixed_month = shift_month(&app.fixed_month, 1);
                    app.fixed_paid = db::fixed_paid_map(app.conn, &app.fixed_month)?;
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('e') if app.tab == 2 => {
                    if let Some(f) = app.fixed.get(app.sel).cloned() {
                        next = Mode::FixedForm(Box::new(app.fixed_form_from(&f)));
                    }
                }
                KeyCode::Char('d') if app.tab == 2 => {
                    if let Some(f) = app.fixed.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!(
                                "Despesa fixa '{}'? (lançamentos já feitos não serão apagados)",
                                trunc(&f.name, 24)
                            ),
                            action: DeleteAction::Fixed { id: f.id },
                        };
                    }
                }
                KeyCode::Char('p') | KeyCode::Enter if app.tab == 2 => {
                    if let Some(f) = app.fixed.get(app.sel).cloned() {
                        if let Some(tid) = app.fixed_paid.get(&f.id).copied() {
                            next = Mode::ConfirmDelete {
                                label: format!(
                                    "Desfazer o pagamento de '{}' em {}? (apaga o lançamento vinculado)",
                                    trunc(&f.name, 22),
                                    app.fixed_month
                                ),
                                action: DeleteAction::Unlink { tx_id: tid },
                            };
                        } else {
                            next = Mode::TxForm(Box::new(app.fixed_payment_form(&f)));
                        }
                    }
                }
                KeyCode::Char('e') | KeyCode::Enter if app.tab == 1 => {
                    if let Some(tx) = app.view.get(app.sel).cloned() {
                        next = Mode::TxForm(Box::new(app.form_from_tx(&tx)));
                    }
                }
                KeyCode::Char('d') if app.tab == 1 => {
                    if let Some(tx) = app.view.get(app.sel).cloned() {
                        let label = if tx.pair_id.is_some() {
                            format!("Transferência '{}' (as duas pernas)?", trunc(&tx.description, 28))
                        } else {
                            format!(
                                "'{}' {} ({})?",
                                trunc(&tx.description, 28),
                                db::fmt_amount(&tx.kind, tx.amount),
                                tx.account
                            )
                        };
                        next = Mode::ConfirmDelete {
                            label,
                            action: DeleteAction::Tx {
                                id: tx.id,
                                pair_id: tx.pair_id,
                            },
                        };
                    }
                }
                KeyCode::Char('/') if app.tab == 1 => {
                    next = Mode::Search;
                }
                KeyCode::Char('f') if app.tab == 1 => {
                    // cicla filtro de conta: todas -> cada conta
                    let mut ids: Vec<i64> = app.accounts_lite.iter().map(|a| a.id).collect();
                    let cur = app.f_account;
                    let pos = match cur {
                        None => None,
                        Some(id) => ids.iter().position(|x| *x == id),
                    };
                    let nxt = match pos {
                        None => ids.first().copied(),
                        Some(i) if i + 1 < ids.len() => Some(ids[i + 1]),
                        Some(_) => None,
                    };
                    if nxt.is_none() {
                        ids.clear();
                    }
                    app.f_account = nxt;
                    app.apply_filters();
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('c') if app.tab == 1 => {
                    let cats = app.categories.clone();
                    let pos = app
                        .f_category
                        .as_ref()
                        .and_then(|c| cats.iter().position(|x| x == c));
                    let nxt = match pos {
                        None => cats.first().cloned(),
                        Some(i) if i + 1 < cats.len() => Some(cats[i + 1].clone()),
                        Some(_) => None,
                    };
                    app.f_category = nxt;
                    app.apply_filters();
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('x') if app.tab == 1 => {
                    app.f_account = None;
                    app.f_category = None;
                    app.f_search.clear();
                    app.apply_filters();
                    app.message = Some("filtros limpos".into());
                }
                _ => {}
            }
            app.mode = next;
            Ok(quit)
        }
        Mode::Search => {
            match k.code {
                KeyCode::Esc => {
                    app.f_search.clear();
                    app.apply_filters();
                }
                KeyCode::Enter => {}
                KeyCode::Backspace => {
                    app.f_search.pop();
                    app.sel = 0;
                    app.offset = 0;
                    app.apply_filters();
                }
                KeyCode::Char(c) => {
                    app.f_search.push(c);
                    app.sel = 0;
                    app.offset = 0;
                    app.apply_filters();
                }
                _ => {}
            }
            app.mode = Mode::Search;
            if k.code == KeyCode::Enter || k.code == KeyCode::Esc {
                app.mode = Mode::Normal;
            }
            Ok(false)
        }
        Mode::TxForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    let n = f.active().len();
                    f.focus = (f.focus + 1) % n;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    let n = f.active().len();
                    f.focus = (f.focus + n - 1) % n;
                    f.error = None;
                }
                KeyCode::Enter => match save_tx_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    match f.focused() {
                        Field::Kind => {
                            f.kind = f.kind.shift(d);
                            f.focus = f.focus.min(f.active().len() - 1);
                        }
                        Field::Account => {
                            let n = app.accounts_lite.len();
                            if n > 0 {
                                f.acc_idx = ((f.acc_idx as i32 + d).rem_euclid(n as i32)) as usize;
                            }
                        }
                        Field::ToAccount => {
                            let n = app.accounts_lite.len();
                            if n > 0 {
                                f.to_acc_idx = ((f.to_acc_idx as i32 + d).rem_euclid(n as i32)) as usize;
                            }
                        }
                        Field::Excluded => f.excluded = !f.excluded,
                        _ => {}
                    }
                }
                KeyCode::Char(' ') => match f.focused() {
                    Field::Excluded => f.excluded = !f.excluded,
                    Field::Kind => f.kind = f.kind.shift(1),
                    Field::Date => f.date.push(' '),
                    Field::Description => f.description.push(' '),
                    Field::Amount => f.amount.push(' '),
                    Field::ToAmount => f.to_amount.push(' '),
                    Field::Category => f.category.push(' '),
                    _ => {}
                },
                KeyCode::Backspace => match f.focused() {
                    Field::Date => {
                        f.date.pop();
                    }
                    Field::Description => {
                        f.description.pop();
                    }
                    Field::Amount => {
                        f.amount.pop();
                    }
                    Field::ToAmount => {
                        f.to_amount.pop();
                    }
                    Field::Category => {
                        f.category.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focused() {
                                Field::Date => f.date.clear(),
                                Field::Description => f.description.clear(),
                                Field::Amount => f.amount.clear(),
                                Field::ToAmount => f.to_amount.clear(),
                                Field::Category => f.category.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focused() {
                            Field::Date => f.date.push(c),
                            Field::Description => f.description.push(c),
                            Field::Amount => f.amount.push(c),
                            Field::ToAmount => f.to_amount.push(c),
                            Field::Category => f.category.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::TxForm(f);
            }
            Ok(false)
        }
        Mode::AccForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => f.focus = (f.focus + 1) % 3,
                KeyCode::BackTab | KeyCode::Up => f.focus = (f.focus + 2) % 3,
                KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if f.focus == 1 => {
                    f.kind_btc = !f.kind_btc;
                }
                KeyCode::Enter => match save_acc_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.name.pop();
                    }
                    2 => {
                        f.currency.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.name.clear(),
                                2 => f.currency.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            2 if !f.kind_btc => f.currency.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::AccForm(f);
            }
            Ok(false)
        }
        Mode::ConfirmDelete { label, action } => {
            match k.code {
                KeyCode::Char('s') | KeyCode::Char('y') | KeyCode::Char('S') | KeyCode::Char('Y') => {
                    match action {
                        DeleteAction::Tx { id, pair_id } => {
                            if let Some(pid) = pair_id {
                                db::delete_pair(app.conn, pid)?;
                            } else {
                                db::delete_tx(app.conn, id)?;
                            }
                            app.message = Some("transação excluída".into());
                        }
                        DeleteAction::Fixed { id } => {
                            db::delete_fixed(app.conn, id)?;
                            app.message = Some("despesa fixa excluída".into());
                        }
                        DeleteAction::Unlink { tx_id } => {
                            db::delete_tx(app.conn, tx_id)?;
                            app.message = Some("pagamento desfeito — ocorrência voltou a pendente".into());
                        }
                    }
                    app.reload()?;
                    if app.sel >= app.len() {
                        app.sel = app.len().saturating_sub(1);
                    }
                }
                _ => {
                    app.mode = Mode::ConfirmDelete { label, action };
                    return Ok(false);
                }
            }
            Ok(false)
        }
        Mode::FixedForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 6;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 5) % 6;
                    f.error = None;
                }
                KeyCode::Enter => match save_fixed_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    match f.focus {
                        3 => {
                            let n = app.accounts_lite.len();
                            if n > 0 {
                                f.acc_idx = ((f.acc_idx as i32 + d).rem_euclid(n as i32)) as usize;
                            }
                        }
                        5 => f.enabled = !f.enabled,
                        _ => {}
                    }
                }
                KeyCode::Char(' ') => match f.focus {
                    0 => f.name.push(' '),
                    4 => f.category.push(' '),
                    5 => f.enabled = !f.enabled,
                    _ => {}
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.name.pop();
                    }
                    1 => {
                        f.amount.pop();
                    }
                    2 => {
                        f.day.pop();
                    }
                    4 => {
                        f.category.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.name.clear(),
                                1 => f.amount.clear(),
                                2 => f.day.clear(),
                                4 => f.category.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            1 => f.amount.push(c),
                            2 => f.day.push(c),
                            4 => f.category.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::FixedForm(f);
            }
            Ok(false)
        }
    }
}

fn save_tx_form(app: &mut App, f: &mut TxForm) -> Result<String> {
    let date = f.date.trim().to_string();
    if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
        anyhow::bail!("data inválida — use AAAA-MM-DD");
    }
    let description = f.description.trim().to_string();
    if description.is_empty() {
        anyhow::bail!("descrição vazia");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow::anyhow!("valor inválido (use número positivo, ex.: 25.00)"))?;
    if app.accounts_lite.is_empty() {
        anyhow::bail!("nenhuma conta cadastrada");
    }
    let acc = &app.accounts_lite[f.acc_idx.min(app.accounts_lite.len() - 1)].clone();
    let cat_name = f.category.trim();
    let cat_id = if cat_name.is_empty() {
        None
    } else {
        Some(db::get_or_create_category(app.conn, cat_name)?)
    };
    let excluded = f.excluded;

    // chamada de edição: apaga o que existia (e a outra perna, se transferência)
    if let Some(id) = f.editing_id {
        if let Some(pid) = db::transactions(app.conn)?
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.pair_id)
        {
            db::delete_pair(app.conn, pid)?;
        } else {
            db::delete_tx(app.conn, id)?;
        }
    }

    let msg;
    match f.kind {
        TxKind::Expense | TxKind::Income => {
            let units = to_units(amount, &acc.kind);
            let signed = if f.kind == TxKind::Expense { -units } else { units };
            db::insert_tx(
                app.conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: acc.id,
                    amount: signed,
                    excluded,
                    pair_id: None,
                    fixed_expense_id: f.fixed_link.as_ref().map(|(id, _)| *id),
                    fixed_ref: f.fixed_link.as_ref().map(|(_, r)| r.clone()),
                },
            )?;
            msg = format!("{} salva: {}", f.kind.label().to_lowercase(), description);
        }
        TxKind::Transfer => {
            let to = app.accounts_lite[f.to_acc_idx.min(app.accounts_lite.len() - 1)].clone();
            if to.id == acc.id {
                anyhow::bail!("conta destino igual à origem");
            }
            let to_amount =
                parse_amount(&f.to_amount).ok_or_else(|| anyhow::anyhow!("valor destino inválido"))?;
            let pid = db::next_pair_id(app.conn)?;
            db::insert_tx(
                app.conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: acc.id,
                    amount: -to_units(amount, &acc.kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            db::insert_tx(
                app.conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: to.id,
                    amount: to_units(to_amount, &to.kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            msg = format!("transferência salva: {} → {}", acc.name, to.name);
        }
    }
    app.reload()?;
    Ok(msg)
}

fn save_acc_form(app: &mut App, f: &mut AccForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    if app.accounts_lite.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
        anyhow::bail!("já existe uma conta com esse nome");
    }
    let (kind, cur) = if f.kind_btc {
        ("btc", "BTC".to_string())
    } else {
        let c = f.currency.trim().to_uppercase();
        if c.len() != 3 || !c.chars().all(|ch| ch.is_ascii_alphabetic()) {
            anyhow::bail!("moeda inválida (use 3 letras, ex.: BRL)");
        }
        ("fiat", c)
    };
    db::get_or_create_account(app.conn, &name, kind, &cur)?;
    app.reload()?;
    Ok(format!("conta criada: {name} [{cur}]"))
}

fn shift_month(m: &str, delta: i32) -> String {
    let base = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let nd = if delta >= 0 {
        base.checked_add_months(Months::new(delta as u32))
    } else {
        base.checked_sub_months(Months::new((-delta) as u32))
    }
    .unwrap_or(base);
    nd.format("%Y-%m").to_string()
}

fn save_fixed_form(app: &mut App, f: &mut FixedForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow::anyhow!("valor inválido (ex.: 206.90)"))?;
    let day: i64 = f
        .day
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("dia inválido (1 a 28)"))?;
    if !(1..=28).contains(&day) {
        anyhow::bail!("dia deve ser entre 1 e 28");
    }
    if app.accounts_lite.is_empty() {
        anyhow::bail!("nenhuma conta cadastrada");
    }
    let acc = app.accounts_lite[f.acc_idx.min(app.accounts_lite.len() - 1)].clone();
    let cat_id = if f.category.trim().is_empty() {
        None
    } else {
        Some(db::get_or_create_category(app.conn, f.category.trim())?)
    };
    let nf = db::NewFixed {
        name: name.clone(),
        amount: to_units(amount, &acc.kind),
        day,
        account_id: acc.id,
        category_id: cat_id,
        enabled: f.enabled,
    };
    if let Some(id) = f.editing_id {
        db::update_fixed(app.conn, id, &nf)?;
    } else {
        db::insert_fixed(app.conn, &nf)?;
    }
    app.reload()?;
    Ok(format!("despesa fixa salva: {name}"))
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

    // modal / popups
    match &app.mode {
        Mode::TxForm(fm) => draw_tx_form(f, app, fm),
        Mode::AccForm(fm) => draw_acc_form(f, fm),
        Mode::FixedForm(fm) => draw_fixed_form(f, app, fm),
        Mode::ConfirmDelete { label, .. } => {
            let area = centered_rect(f.area(), 60, 7);
            f.render_widget(Clear, area);
            let txt = vec![
                Line::from(Span::styled(label.clone(), Style::default().fg(Color::White))),
                Line::from(""),
                Line::from(Span::styled(
                    "s = excluir   ·   n / Esc = cancelar",
                    Style::default().fg(Color::Yellow),
                )),
            ];
            let p = Paragraph::new(txt)
                .block(Block::default().borders(Borders::ALL).title("Confirmar exclusão"))
                .wrap(Wrap { trim: true });
            f.render_widget(p, area);
        }
        _ => {}
    }

    let help = match &app.mode {
        Mode::Normal if app.tab == 1 => {
            "a nova · e editar · d excluir · / buscar · f conta · c categoria · x limpar filtros · Tab abas · q sair"
        }
        Mode::Normal if app.tab == 2 => {
            "a nova fixa · e editar · d excluir · Enter/p pagar ou desfazer · [ ] mudar mês · Tab abas · q sair"
        }
        Mode::Normal if app.tab == 0 => "n nova conta · a nova transação · Tab abas · q sair",
        Mode::Normal => "Tab abas · ↑↓ rolar · r recarregar · q sair",
        Mode::Search => "digite para filtrar · Enter confirmar · Esc limpar",
        _ => "Tab/↑↓ campos · ←→ opções · Ctrl+U limpar campo · Enter salvar · Esc cancelar",
    };
    let status = match &app.message {
        Some(m) => format!("  ·  {m}"),
        None => String::new(),
    };
    let footer = Paragraph::new(Line::from(vec![
        Span::styled(help, Style::default().fg(Color::DarkGray)),
        Span::styled(status, Style::default().fg(Color::Green)),
    ]));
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
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }

    let mut title = format!("Transações ({}/{})", app.view.len(), app.txs.len());
    if let Some(id) = app.f_account {
        if let Some(a) = app.accounts_lite.iter().find(|a| a.id == id) {
            title.push_str(&format!("  conta: {}", a.name));
        }
    }
    if let Some(c) = &app.f_category {
        title.push_str(&format!("  cat: {}", c));
    }
    if !app.f_search.is_empty() {
        title.push_str(&format!("  busca: \"{}\"{}", app.f_search, if matches!(app.mode, Mode::Search) { "_" } else { "" }));
    }

    let header = Row::new(vec!["Data", "Descrição", "Categoria", "Valor", "Conta"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = app
        .view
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
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(
        Style::default()
            .bg(Color::Rgb(40, 40, 60))
            .add_modifier(Modifier::BOLD),
    );

    let sel = if app.view.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

fn draw_fixed(f: &mut Frame, app: &mut App, area: Rect) {
    let visible = area.height.saturating_sub(3) as usize;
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
        let p = Paragraph::new("Nenhuma despesa fixa cadastrada — tecle a para criar.")
            .block(Block::default().borders(Borders::ALL).title(title))
            .wrap(Wrap { trim: true });
        f.render_widget(p, area);
        return;
    }

    let header = Row::new(vec!["Status", "Nome", "Dia", "Valor", "Conta", "Categoria"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = app
        .fixed
        .iter()
        .map(|x| {
            let paid = app.fixed_paid.contains_key(&x.id);
            let (status_txt, status_color) = if !x.enabled {
                ("inativa", Color::DarkGray)
            } else if paid {
                ("● PAGO", Color::Green)
            } else {
                ("○ PENDENTE", Color::Yellow)
            };
            let base = if x.enabled { Style::default() } else { Style::default().fg(Color::DarkGray) };
            Row::new(vec![
                Cell::from(status_txt).style(Style::default().fg(status_color)),
                Cell::from(trunc(&x.name, 26)),
                Cell::from(format!("{:02}", x.day)),
                Cell::from(db::fmt_amount(&x.account_kind, x.amount)),
                Cell::from(x.account_name.clone()),
                Cell::from(x.category_name.clone()),
            ])
            .style(base)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(12),
            Constraint::Min(20),
            Constraint::Length(4),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(
        Style::default()
            .bg(Color::Rgb(40, 40, 60))
            .add_modifier(Modifier::BOLD),
    );

    let sel = if app.fixed.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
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

fn input_span(value: &str, focused: bool, is_text: bool) -> Span<'static> {
    let shown = if is_text && focused {
        format!("{value}_")
    } else {
        value.to_string()
    };
    let style = if focused {
        Style::default().fg(Color::Black).bg(Color::Yellow)
    } else {
        Style::default().fg(Color::White)
    };
    Span::styled(format!(" {shown:<28}"), style)
}

fn draw_tx_form(f: &mut Frame, app: &App, fm: &TxForm) {
    let active = fm.active();
    let height = active.len() as u16 + 6;
    let area = centered_rect(f.area(), 66, height);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() { "Editar transação" } else { "Nova transação" };
    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let focused = fm.focused();
    let mut lines: Vec<Line> = Vec::new();
    for field in active {
        let is_f = field == focused;
        let label = Span::styled(format!("{:<15}", field.label()), Style::default().fg(Color::Gray));
        let value_span = match field {
            Field::Date => input_span(&fm.date, is_f, true),
            Field::Description => input_span(&fm.description, is_f, true),
            Field::Amount => input_span(&fm.amount, is_f, true),
            Field::ToAmount => input_span(&fm.to_amount, is_f, true),
            Field::Category => input_span(&fm.category, is_f, true),
            Field::Kind => input_span(&format!("‹ {} ›", fm.kind.label()), is_f, false),
            Field::Account => {
                let name = app
                    .accounts_lite
                    .get(fm.acc_idx)
                    .map(|a| format!("{} [{}]", a.name, a.currency))
                    .unwrap_or_else(|| "(sem contas)".into());
                input_span(&format!("‹ {name} ›"), is_f, false)
            }
            Field::ToAccount => {
                let name = app
                    .accounts_lite
                    .get(fm.to_acc_idx)
                    .map(|a| format!("{} [{}]", a.name, a.currency))
                    .unwrap_or_else(|| "(sem contas)".into());
                input_span(&format!("‹ {name} ›"), is_f, false)
            }
            Field::Excluded => input_span(
                if fm.excluded { "[x] Sim" } else { "[ ] Não" },
                is_f,
                false,
            ),
        };
        lines.push(Line::from(vec![label, value_span]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(Color::Red),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "Tab/↑↓: campo · ←→: opção · Ctrl+U: limpar · Enter: salvar · Esc: cancelar",
        Style::default().fg(Color::DarkGray),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_acc_form(f: &mut Frame, fm: &AccForm) {
    let area = centered_rect(f.area(), 56, 9);
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title("Nova conta");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![
        Line::from(vec![
            Span::styled(format!("{:<12}", "Nome"), Style::default().fg(Color::Gray)),
            input_span(&fm.name, fm.focus == 0, true),
        ]),
        Line::from(vec![
            Span::styled(format!("{:<12}", "Tipo"), Style::default().fg(Color::Gray)),
            input_span(
                &format!("‹ {} ›", if fm.kind_btc { "Bitcoin (btc)" } else { "Fiat" }),
                fm.focus == 1,
                false,
            ),
        ]),
        Line::from(vec![
            Span::styled(format!("{:<12}", "Moeda"), Style::default().fg(Color::Gray)),
            if fm.kind_btc {
                input_span("(BTC)", false, false)
            } else {
                input_span(&fm.currency, fm.focus == 2, true)
            },
        ]),
    ];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(format!("! {err}"), Style::default().fg(Color::Red))));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_fixed_form(f: &mut Frame, app: &App, fm: &FixedForm) {
    let area = centered_rect(f.area(), 62, 12);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() { "Editar despesa fixa" } else { "Nova despesa fixa" };
    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let labels = ["Nome", "Valor", "Dia", "Conta", "Categoria", "Ativa"];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.name, is_f, true),
            1 => input_span(&fm.amount, is_f, true),
            2 => input_span(&fm.day, is_f, true),
            3 => {
                let name = app
                    .accounts_lite
                    .get(fm.acc_idx)
                    .map(|a| format!("{} [{}]", a.name, a.currency))
                    .unwrap_or_else(|| "(sem contas)".into());
                input_span(&format!("‹ {name} ›"), is_f, false)
            }
            4 => input_span(&fm.category, is_f, true),
            _ => input_span(if fm.enabled { "[x] Sim" } else { "[ ] Não" }, is_f, false),
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{:<12}", lab), Style::default().fg(Color::Gray)),
            value,
        ]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(format!("! {err}"), Style::default().fg(Color::Red))));
    }
    f.render_widget(Paragraph::new(lines), inner);
}
