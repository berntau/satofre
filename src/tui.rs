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
use crate::report;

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

const ASSET_KINDS: [&str; 5] = ["Ação", "ETF", "Cripto", "Commodity", "Outro"];
const LINE_KIND_IDS: [&str; 3] = ["buy", "sell", "setup"];

fn line_kind_idx(k: &str) -> usize {
    match k {
        "sell" => 1,
        "setup" => 2,
        _ => 0,
    }
}
fn line_kind_label(k: &str) -> &'static str {
    match k {
        "sell" => "Venda",
        "setup" => "Posição inicial",
        _ => "Compra",
    }
}
fn asset_kind_idx(k: &str) -> usize {
    ASSET_KINDS.iter().position(|x| *x == k).unwrap_or(4)
}

struct AssetForm {
    editing_id: Option<i64>,
    name: String,
    kind_idx: usize,
    quantity: String,
    price: String,
    currency: String,
    focus: usize,
    error: Option<String>,
}

struct ProfileForm {
    editing_id: Option<i64>,
    name: String,
    error: Option<String>,
}

struct LineForm {
    editing_id: Option<i64>,
    profile_id: i64,
    kind_idx: usize,
    date: String,
    quantity: String,
    amount: String,
    comment: String,
    focus: usize,
    error: Option<String>,
}

#[derive(Clone)]
enum DeleteAction {
    Tx { id: i64, pair_id: Option<i64> },
    Fixed { id: i64 },
    Unlink { tx_id: i64 },
    Asset { id: i64 },
    Profile { id: i64 },
    Line { id: i64 },
}

enum Mode {
    Normal,
    TxForm(Box<TxForm>),
    AccForm(AccForm),
    FixedForm(Box<FixedForm>),
    AssetForm(Box<AssetForm>),
    ProfileForm(Box<ProfileForm>),
    LineForm(Box<LineForm>),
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
    report_month: String,
    profiles: Vec<db::Profile>,
    prof_lines: Vec<db::ProfileLine>,
    profile_open: Option<i64>,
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
            report_month: Local::now().format("%Y-%m").to_string(),
            profiles: vec![],
            prof_lines: vec![],
            profile_open: None,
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
        self.profiles = db::profiles(self.conn)?;
        if let Some(pid) = self.profile_open {
            if self.profiles.iter().any(|p| p.id == pid) {
                self.prof_lines = db::profile_lines(self.conn, pid)?;
            } else {
                self.profile_open = None;
                self.prof_lines.clear();
            }
        } else {
            self.prof_lines.clear();
        }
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
            4 => {
                if self.profile_open.is_some() {
                    self.prof_lines.len()
                } else {
                    self.profiles.len()
                }
            }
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
        let (assets_cents, _) = report::assets_value_brl(self.conn);
        if let Some(p) = self.price {
            let total_brl = (fiat_cents + assets_cents) as f64 / 100.0 + btc_sats as f64 / 1e8 * p;
            let total_sats =
                btc_sats + ((fiat_cents + assets_cents) as f64 / 100.0 / p * 1e8) as i64;
            ((total_brl * 100.0).round() as i64, total_sats)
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

    fn new_asset_form(&self) -> AssetForm {
        AssetForm {
            editing_id: None,
            name: String::new(),
            kind_idx: 0,
            quantity: String::new(),
            price: String::new(),
            currency: "USD".into(),
            focus: 0,
            error: None,
        }
    }

    fn asset_form_from(&self, a: &db::AssetRow) -> AssetForm {
        AssetForm {
            editing_id: Some(a.id),
            name: a.name.clone(),
            kind_idx: asset_kind_idx(&a.kind),
            quantity: trim_float(a.quantity),
            price: trim_float(a.price),
            currency: a.currency.clone(),
            focus: 0,
            error: None,
        }
    }

    fn new_line_form(&self, profile_id: i64) -> LineForm {
        LineForm {
            editing_id: None,
            profile_id,
            kind_idx: 0,
            date: Local::now().format("%Y-%m-%d").to_string(),
            quantity: String::new(),
            amount: String::new(),
            comment: String::new(),
            focus: 0,
            error: None,
        }
    }

    fn line_form_from(&self, l: &db::ProfileLine) -> LineForm {
        LineForm {
            editing_id: Some(l.id),
            profile_id: l.profile_id,
            kind_idx: line_kind_idx(&l.kind),
            date: l.date.clone(),
            quantity: l.quantity.to_string(),
            amount: format!("{:.2}", l.amount as f64 / 100.0),
            comment: l.comment.clone(),
            focus: 0,
            error: None,
        }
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
                    if app.tab == 4 && app.profile_open.is_some() {
                        app.profile_open = None;
                        app.prof_lines.clear();
                        app.sel = 0;
                        app.offset = 0;
                    } else if app.has_filter() {
                        app.f_account = None;
                        app.f_category = None;
                        app.f_search.clear();
                        app.apply_filters();
                        app.message = Some("filtros limpos".into());
                    }
                }
                KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                    app.set_tab((app.tab + 1) % 6)
                }
                KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                    app.set_tab((app.tab + 5) % 6)
                }
                KeyCode::Char('1') => app.set_tab(0),
                KeyCode::Char('2') => app.set_tab(1),
                KeyCode::Char('3') => app.set_tab(2),
                KeyCode::Char('4') => app.set_tab(3),
                KeyCode::Char('5') => app.set_tab(4),
                KeyCode::Char('6') => app.set_tab(5),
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
                    } else if app.tab == 3 {
                        next = Mode::AssetForm(Box::new(app.new_asset_form()));
                    } else if app.tab == 4 {
                        if let Some(pid) = app.profile_open {
                            next = Mode::LineForm(Box::new(app.new_line_form(pid)));
                        } else {
                            next = Mode::ProfileForm(Box::new(ProfileForm {
                                editing_id: None,
                                name: String::new(),
                                error: None,
                            }));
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
                KeyCode::Char('[') if app.tab == 5 => {
                    app.report_month = shift_month(&app.report_month, -1);
                }
                KeyCode::Char(']') if app.tab == 5 => {
                    app.report_month = shift_month(&app.report_month, 1);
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
                KeyCode::Char('e') | KeyCode::Char('p') if app.tab == 3 => {
                    if let Some(a) = app.assets.get(app.sel).cloned() {
                        let mut f = app.asset_form_from(&a);
                        if k.code == KeyCode::Char('p') {
                            f.focus = 3;
                        }
                        next = Mode::AssetForm(Box::new(f));
                    }
                }
                KeyCode::Char('d') if app.tab == 3 => {
                    if let Some(a) = app.assets.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!(
                                "Ativo '{}' ({:.6} × {:.2} {})?",
                                trunc(&a.name, 24),
                                a.quantity,
                                a.price,
                                a.currency
                            ),
                            action: DeleteAction::Asset { id: a.id },
                        };
                    }
                }
                KeyCode::Enter if app.tab == 4 && app.profile_open.is_none() => {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        app.profile_open = Some(p.id);
                        app.prof_lines = db::profile_lines(app.conn, p.id)?;
                        app.sel = 0;
                        app.offset = 0;
                    }
                }
                KeyCode::Char('e') if app.tab == 4 && app.profile_open.is_none() => {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        next = Mode::ProfileForm(Box::new(ProfileForm {
                            editing_id: Some(p.id),
                            name: p.name.clone(),
                            error: None,
                        }));
                    }
                }
                KeyCode::Char('d') if app.tab == 4 && app.profile_open.is_none() => {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!("Perfil '{}' e todas as suas linhas?", trunc(&p.name, 28)),
                            action: DeleteAction::Profile { id: p.id },
                        };
                    }
                }
                KeyCode::Char('e') if app.tab == 4 && app.profile_open.is_some() => {
                    if let Some(l) = app.prof_lines.get(app.sel).cloned() {
                        next = Mode::LineForm(Box::new(app.line_form_from(&l)));
                    }
                }
                KeyCode::Char('d') if app.tab == 4 && app.profile_open.is_some() => {
                    if let Some(l) = app.prof_lines.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!(
                                "Linha {} de {} ({})?",
                                line_kind_label(&l.kind),
                                l.date,
                                fmt_int(l.quantity)
                            ),
                            action: DeleteAction::Line { id: l.id },
                        };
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
        Mode::AssetForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 5;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 4) % 5;
                    f.error = None;
                }
                KeyCode::Enter => match save_asset_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right if f.focus == 1 => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    let n = ASSET_KINDS.len() as i32;
                    f.kind_idx = ((f.kind_idx as i32 + d).rem_euclid(n)) as usize;
                }
                KeyCode::Char(' ') => match f.focus {
                    0 => f.name.push(' '),
                    1 => f.kind_idx = (f.kind_idx + 1) % ASSET_KINDS.len(),
                    _ => {}
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.name.pop();
                    }
                    2 => {
                        f.quantity.pop();
                    }
                    3 => {
                        f.price.pop();
                    }
                    4 => {
                        f.currency.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.name.clear(),
                                2 => f.quantity.clear(),
                                3 => f.price.clear(),
                                4 => f.currency.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            2 => f.quantity.push(c),
                            3 => f.price.push(c),
                            4 => f.currency.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::AssetForm(f);
            }
            Ok(false)
        }
        Mode::ProfileForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Enter => match save_profile_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Backspace => {
                    f.name.pop();
                }
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            f.name.clear();
                        }
                    } else if !c.is_control() {
                        f.name.push(c);
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::ProfileForm(f);
            }
            Ok(false)
        }
        Mode::LineForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 5;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 4) % 5;
                    f.error = None;
                }
                KeyCode::Enter => match save_line_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right if f.focus == 1 => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    f.kind_idx = ((f.kind_idx as i32 + d).rem_euclid(3)) as usize;
                }
                KeyCode::Char(' ') => match f.focus {
                    0 => f.date.push(' '),
                    1 => f.kind_idx = (f.kind_idx + 1) % 3,
                    4 => f.comment.push(' '),
                    _ => {}
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.date.pop();
                    }
                    2 => {
                        f.quantity.pop();
                    }
                    3 => {
                        f.amount.pop();
                    }
                    4 => {
                        f.comment.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.date.clear(),
                                2 => f.quantity.clear(),
                                3 => f.amount.clear(),
                                4 => f.comment.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.date.push(c),
                            2 => f.quantity.push(c),
                            3 => f.amount.push(c),
                            4 => f.comment.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::LineForm(f);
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
                        DeleteAction::Asset { id } => {
                            db::delete_asset(app.conn, id)?;
                            app.message = Some("ativo excluído".into());
                        }
                        DeleteAction::Profile { id } => {
                            db::delete_profile(app.conn, id)?;
                            app.message = Some("perfil excluído".into());
                        }
                        DeleteAction::Line { id } => {
                            db::delete_line(app.conn, id)?;
                            app.message = Some("linha excluída".into());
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

fn save_asset_form(app: &mut App, f: &mut AssetForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    let quantity: f64 = f
        .quantity
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| anyhow::anyhow!("quantidade inválida (ex.: 2.1909)"))?;
    if quantity < 0.0 || !quantity.is_finite() {
        anyhow::bail!("quantidade inválida");
    }
    let price: f64 = f
        .price
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| anyhow::anyhow!("preço inválido (ex.: 70.42)"))?;
    if price < 0.0 || !price.is_finite() {
        anyhow::bail!("preço inválido");
    }
    let currency = f.currency.trim().to_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        anyhow::bail!("moeda inválida (3 letras, ex.: USD)");
    }
    let kind = ASSET_KINDS[f.kind_idx.min(ASSET_KINDS.len() - 1)];
    if let Some(id) = f.editing_id {
        db::update_asset(app.conn, id, &name, kind, quantity, price, &currency)?;
    } else {
        db::insert_asset(app.conn, &name, kind, quantity, price, &currency)?;
    }
    app.reload()?;
    Ok(format!("ativo salvo: {name}"))
}

fn save_profile_form(app: &mut App, f: &mut ProfileForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    if let Some(id) = f.editing_id {
        db::update_profile(app.conn, id, &name)?;
    } else {
        db::insert_profile(app.conn, &name)?;
    }
    app.reload()?;
    Ok(format!("perfil salvo: {name}"))
}

fn save_line_form(app: &mut App, f: &mut LineForm) -> Result<String> {
    let date = f.date.trim().to_string();
    if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
        anyhow::bail!("data inválida — use AAAA-MM-DD");
    }
    let qty: i64 = f
        .quantity
        .trim()
        .replace('.', "")
        .parse()
        .map_err(|_| anyhow::anyhow!("quantidade inválida (em sats, só números)"))?;
    if qty <= 0 {
        anyhow::bail!("quantidade deve ser > 0");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow::anyhow!("valor inválido (ex.: 100.00)"))?;
    let cents = (amount * 100.0).round() as i64;
    let kind = LINE_KIND_IDS[f.kind_idx.min(2)];
    let comment = f.comment.trim().to_string();
    if let Some(id) = f.editing_id {
        db::update_line(app.conn, id, kind, &date, qty, cents, &comment)?;
    } else {
        db::insert_line(app.conn, f.profile_id, kind, &date, qty, cents, &comment)?;
    }
    app.reload()?;
    Ok("linha salva".into())
}

fn fmt_int(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

fn trim_float(v: f64) -> String {
    let s = format!("{:.8}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

fn profile_summary(lines: &[db::ProfileLine]) -> (i64, i64, f64) {
    let mut qty = 0i64;
    let mut cost = 0i64;
    for l in lines {
        match l.kind.as_str() {
            "sell" => {
                if qty > 0 {
                    let avg = cost as f64 / qty as f64;
                    let q = l.quantity.min(qty);
                    cost -= (avg * q as f64).round() as i64;
                    qty -= q;
                }
            }
            _ => {
                qty += l.quantity;
                cost += l.amount;
            }
        }
    }
    let avg_cents_per_btc = if qty > 0 { cost as f64 / qty as f64 * 1e8 } else { 0.0 };
    (qty, cost, avg_cents_per_btc)
}

fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .split(area);

    let titles = [
        "1 Resumo",
        "2 Transações",
        "3 Fixos",
        "4 Ativos",
        "5 Preço Médio",
        "6 Relatórios",
    ];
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
        3 => draw_assets(f, app, chunks[1]),
        4 => draw_profiles(f, app, chunks[1]),
        _ => draw_reports(f, app, chunks[1]),
    }

    // modal / popups
    match &app.mode {
        Mode::TxForm(fm) => draw_tx_form(f, app, fm),
        Mode::AccForm(fm) => draw_acc_form(f, fm),
        Mode::FixedForm(fm) => draw_fixed_form(f, app, fm),
        Mode::AssetForm(fm) => draw_asset_form(f, app, fm),
        Mode::ProfileForm(fm) => draw_profile_form(f, fm),
        Mode::LineForm(fm) => draw_line_form(f, fm),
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
        Mode::Normal if app.tab == 3 => {
            "a novo ativo · e editar · p preço · d excluir · Tab abas · q sair"
        }
        Mode::Normal if app.tab == 4 && app.profile_open.is_some() => {
            "a nova linha · e editar · d excluir · Esc voltar aos perfis · Tab abas · q sair"
        }
        Mode::Normal if app.tab == 4 => {
            "a novo perfil · e renomear · d excluir · Enter abrir · Tab abas · q sair"
        }
        Mode::Normal if app.tab == 5 => "[ ] mudar mês · Tab abas · q sair",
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
    let visible = area.height.saturating_sub(3) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }
    let mut totals: Vec<(String, f64)> = Vec::new();
    for a in &app.assets {
        let v = a.quantity * a.price;
        if let Some(t) = totals.iter_mut().find(|(c, _)| *c == a.currency) {
            t.1 += v;
        } else {
            totals.push((a.currency.clone(), v));
        }
    }
    let tot_txt = totals
        .iter()
        .map(|(c, v)| format!("{c} {v:.2}"))
        .collect::<Vec<_>>()
        .join(" · ");
    let title = if tot_txt.is_empty() {
        "Ativos".to_string()
    } else {
        format!("Ativos · {tot_txt}")
    };
    if app.assets.is_empty() {
        let p = Paragraph::new("Nenhum ativo cadastrado — tecle a para adicionar (ações, cripto, ETF...).")
            .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(p, area);
        return;
    }
    let header = Row::new(vec!["Ativo", "Tipo", "Qtd", "Preço", "Valor"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = app
        .assets
        .iter()
        .map(|a| {
            Row::new(vec![
                Cell::from(a.name.clone()),
                Cell::from(a.kind.clone()),
                Cell::from(trim_float(a.quantity)),
                Cell::from(format!("{} {:.2}", a.currency, a.price)),
                Cell::from(format!("{} {:.2}", a.currency, a.quantity * a.price))
                    .style(Style::default().fg(Color::Green)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Min(14),
            Constraint::Length(11),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(Style::default().bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD));
    let sel = if app.assets.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

fn draw_profiles(f: &mut Frame, app: &mut App, area: Rect) {
    let visible = area.height.saturating_sub(3) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }
    let price = app.price;

    if let Some(pid) = app.profile_open {
        let pname = app
            .profiles
            .iter()
            .find(|p| p.id == pid)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let (qty, cost, avg_cpb) = profile_summary(&app.prof_lines);
        let avg_brl = avg_cpb / 100.0;
        let mut sum_lines: Vec<Line> = vec![Line::from(vec![
            Span::styled("Sats  ", Style::default().fg(Color::Gray)),
            Span::styled(fmt_int(qty), Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::raw("   "),
            Span::styled("Custo  ", Style::default().fg(Color::Gray)),
            Span::styled(db::fmt_brl(cost), Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw("   "),
            Span::styled("Média  ", Style::default().fg(Color::Gray)),
            Span::styled(
                db::fmt_brl(avg_cpb.round() as i64),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
        ])];
        if let Some(pr) = price {
            let pct = if avg_brl > 0.0 { (pr / avg_brl - 1.0) * 100.0 } else { 0.0 };
            let value_brl = qty as f64 / 1e8 * pr;
            let result = value_brl - cost as f64 / 100.0;
            let color = if pct >= 0.0 { Color::Green } else { Color::Red };
            sum_lines.push(Line::from(vec![
                Span::styled("Atual  ", Style::default().fg(Color::Gray)),
                Span::styled(db::fmt_brl((pr * 100.0).round() as i64), Style::default().fg(Color::White)),
                Span::raw("   "),
                Span::styled("Resultado  ", Style::default().fg(Color::Gray)),
                Span::styled(
                    format!("{pct:+.1}%  (R$ {result:+.2})"),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
            ]));
        } else {
            sum_lines.push(Line::from(Span::styled(
                "(sem preço do BTC — use: satofre price AAAA-MM-DD valor)",
                Style::default().fg(Color::DarkGray),
            )));
        }
        let chunks = Layout::vertical([Constraint::Length(4), Constraint::Min(3)]).split(area);
        let head = Paragraph::new(sum_lines).block(Block::default().borders(Borders::ALL).title(format!("Perfil: {pname}")));
        f.render_widget(head, chunks[0]);

        if app.prof_lines.is_empty() {
            let p = Paragraph::new("Sem linhas — tecle a para adicionar uma compra, venda ou posição inicial.")
                .block(Block::default().borders(Borders::ALL).title("Linhas"));
            f.render_widget(p, chunks[1]);
            return;
        }
        let header = Row::new(vec!["Data", "Tipo", "Sats", "Valor (R$)", "Comentário"])
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
        let rows: Vec<Row> = app
            .prof_lines
            .iter()
            .map(|l| {
                Row::new(vec![
                    Cell::from(l.date.clone()),
                    Cell::from(line_kind_label(&l.kind)),
                    Cell::from(fmt_int(l.quantity)).style(Style::default().fg(Color::Yellow)),
                    Cell::from(db::fmt_brl(l.amount)),
                    Cell::from(l.comment.clone()),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Length(11),
                Constraint::Length(15),
                Constraint::Length(13),
                Constraint::Length(14),
                Constraint::Min(16),
            ],
        )
        .header(header)
        .block(Block::default().borders(Borders::ALL).title(format!("Linhas ({})", app.prof_lines.len())))
        .row_highlight_style(Style::default().bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD));
        let sel = if app.prof_lines.is_empty() { None } else { Some(app.sel) };
        let mut st = TableState::default().with_selected(sel);
        *st.offset_mut() = app.offset;
        f.render_stateful_widget(table, chunks[1], &mut st);
        return;
    }

    if app.profiles.is_empty() {
        let p = Paragraph::new("Nenhum perfil — tecle a para criar (ex.: Bitcoin) e cadastrar suas compras.")
            .block(Block::default().borders(Borders::ALL).title("Preço Médio"));
        f.render_widget(p, area);
        return;
    }
    let header = Row::new(vec!["Perfil", "Sats", "Custo", "Média", "Atual", "Resultado"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let mut rows = Vec::new();
    for p in &app.profiles {
        let lines = db::profile_lines(app.conn, p.id).unwrap_or_default();
        let (qty, cost, avg_cpb) = profile_summary(&lines);
        let avg_brl = avg_cpb / 100.0;
        let (atual, res, color) = match price {
            Some(pr) if avg_brl > 0.0 => {
                let pct = (pr / avg_brl - 1.0) * 100.0;
                (
                    db::fmt_brl((pr * 100.0).round() as i64),
                    format!("{pct:+.1}%"),
                    if pct >= 0.0 { Color::Green } else { Color::Red },
                )
            }
            _ => ("—".to_string(), "—".to_string(), Color::DarkGray),
        };
        rows.push(Row::new(vec![
            Cell::from(p.name.clone()),
            Cell::from(fmt_int(qty)),
            Cell::from(db::fmt_brl(cost)),
            Cell::from(db::fmt_brl(avg_cpb.round() as i64)),
            Cell::from(atual),
            Cell::from(res).style(Style::default().fg(color)),
        ]));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Min(16),
            Constraint::Length(13),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(10),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title(format!("Preço Médio ({})", app.profiles.len())))
    .row_highlight_style(Style::default().bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD));
    let sel = if app.profiles.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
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

fn draw_asset_form(f: &mut Frame, _app: &App, fm: &AssetForm) {
    let area = centered_rect(f.area(), 62, 11);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() { "Editar ativo" } else { "Novo ativo" };
    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let labels = ["Nome", "Tipo", "Quantidade", "Preço", "Moeda"];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.name, is_f, true),
            1 => input_span(
                &format!("‹ {} ›", ASSET_KINDS[fm.kind_idx.min(ASSET_KINDS.len() - 1)]),
                is_f,
                false,
            ),
            2 => input_span(&fm.quantity, is_f, true),
            3 => input_span(&fm.price, is_f, true),
            _ => input_span(&fm.currency, is_f, true),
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

fn draw_profile_form(f: &mut Frame, fm: &ProfileForm) {
    let area = centered_rect(f.area(), 50, 7);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() { "Renomear perfil" } else { "Novo perfil de preço médio" };
    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![Line::from(vec![
        Span::styled(format!("{:<10}", "Nome"), Style::default().fg(Color::Gray)),
        input_span(&fm.name, true, true),
    ])];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(format!("! {err}"), Style::default().fg(Color::Red))));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_line_form(f: &mut Frame, fm: &LineForm) {
    let area = centered_rect(f.area(), 64, 11);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() { "Editar linha do perfil" } else { "Nova linha do perfil" };
    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let labels = ["Data", "Tipo", "Sats", "Valor (R$)", "Comentário"];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.date, is_f, true),
            1 => input_span(&format!("‹ {} ›", line_kind_label(LINE_KIND_IDS[fm.kind_idx.min(2)])), is_f, false),
            2 => input_span(&fm.quantity, is_f, true),
            3 => input_span(&fm.amount, is_f, true),
            _ => input_span(&fm.comment, is_f, true),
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

fn draw_reports(f: &mut Frame, app: &mut App, area: Rect) {
    let t = report::totals_now(app.conn);
    let price = t.price.unwrap_or(0.0);
    let mr = report::month_report(app.conn, &app.report_month).unwrap_or(report::MonthReport {
        month: app.report_month.clone(),
        income_cents: 0,
        expense_cents: 0,
        btc_in_sats: 0,
        btc_out_sats: 0,
        by_category: vec![],
    });
    let ath = report::ath_and_max(app.conn).ok();
    let series = report::monthly_series(app.conn, &app.report_month, 12).unwrap_or_default();

    let chunks = Layout::vertical([Constraint::Length(8), Constraint::Min(4)]).split(area);

    let btc_brl = (t.btc_sats as f64 / 1e8 * price * 100.0).round() as i64;
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("Patrimônio hoje  ", Style::default().fg(Color::Gray)),
        Span::styled(
            db::fmt_brl(t.total_brl_cents),
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  ≈  "),
        Span::styled(
            format!("{} sats", fmt_int(t.total_sats)),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("  contas ", Style::default().fg(Color::DarkGray)),
        Span::styled(db::fmt_brl(t.fiat_cents), Style::default().fg(Color::White)),
        Span::styled(" · BTC ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            format!("{} sats ({})", fmt_int(t.btc_sats), db::fmt_brl(btc_brl)),
            Style::default().fg(Color::White),
        ),
        Span::styled(" · ativos ", Style::default().fg(Color::DarkGray)),
        Span::styled(db::fmt_brl(t.assets_cents), Style::default().fg(Color::White)),
        Span::styled(
            format!("   BTC = R$ {:.2}", price),
            Style::default().fg(Color::DarkGray),
        ),
    ]));
    if let Some(a) = &ath {
        let color = if a.decline_pct >= 0.0 { Color::Green } else { Color::Red };
        lines.push(Line::from(vec![
            Span::styled("Máxima histórica ", Style::default().fg(Color::Gray)),
            Span::styled(
                db::fmt_brl(a.ath_cents),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" em {}", a.ath_date),
                Style::default().fg(Color::DarkGray),
            ),
            Span::raw("  ·  hoje "),
            Span::styled(
                format!("{:+.1}%", a.decline_pct),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
        ]));
        let scolor = if a.stack_decline_pct >= 0.0 { Color::Green } else { Color::Red };
        lines.push(Line::from(vec![
            Span::styled("Stack máximo     ", Style::default().fg(Color::Gray)),
            Span::styled(
                format!("{} sats", fmt_int(a.max_stack)),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" em {}", a.max_stack_date),
                Style::default().fg(Color::DarkGray),
            ),
            Span::raw("  ·  hoje "),
            Span::styled(
                format!("{:+.1}%", a.stack_decline_pct),
                Style::default().fg(scolor).add_modifier(Modifier::BOLD),
            ),
        ]));
    } else {
        lines.push(Line::from("(sem dados suficientes para máxima/stack)"));
    }
    let sobra = mr.income_cents - mr.expense_cents;
    lines.push(Line::from(vec![
        Span::styled(format!("Mês {}  ", mr.month), Style::default().fg(Color::Gray)),
        Span::styled("Receitas ", Style::default().fg(Color::DarkGray)),
        Span::styled(db::fmt_brl(mr.income_cents), Style::default().fg(Color::Green)),
        Span::styled(" · Despesas ", Style::default().fg(Color::DarkGray)),
        Span::styled(db::fmt_brl(mr.expense_cents), Style::default().fg(Color::Red)),
        Span::styled(" · Sobra ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            db::fmt_brl(sobra),
            Style::default()
                .fg(if sobra >= 0 { Color::Green } else { Color::Red })
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("BTC no mês       ", Style::default().fg(Color::Gray)),
        Span::styled(
            format!("+{} sats recebidos", fmt_int(mr.btc_in_sats)),
            Style::default().fg(Color::Green),
        ),
        Span::styled(" · ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            format!("-{} sats enviados", fmt_int(mr.btc_out_sats)),
            Style::default().fg(Color::Red),
        ),
    ]));
    if !t.assets_missing_fx.is_empty() {
        lines.push(Line::from(Span::styled(
            format!(
                "sem câmbio para {} — use: satofre fx {} <brl>",
                t.assets_missing_fx.join(", "),
                t.assets_missing_fx[0]
            ),
            Style::default().fg(Color::Yellow),
        )));
    }

    let head = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!("Relatórios · {} · [ ] muda o mês", app.report_month)),
    );
    f.render_widget(head, chunks[0]);

    let cols = Layout::horizontal([Constraint::Percentage(42), Constraint::Percentage(58)]).split(chunks[1]);

    // despesas por categoria
    if mr.by_category.is_empty() {
        let p = Paragraph::new("Sem despesas neste mês.")
            .block(Block::default().borders(Borders::ALL).title("Despesas por categoria"))
            .style(Style::default().fg(Color::DarkGray));
        f.render_widget(p, cols[0]);
    } else {
        let total = mr.expense_cents.max(1);
        let header = Row::new(vec!["Categoria", "Valor", "%"])
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
        let rows: Vec<Row> = mr
            .by_category
            .iter()
            .map(|(c, v)| {
                Row::new(vec![
                    Cell::from(trunc(c, 18)),
                    Cell::from(db::fmt_brl(*v)).style(Style::default().fg(Color::Red)),
                    Cell::from(format!("{:.0}%", *v as f64 / total as f64 * 100.0)),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Min(14),
                Constraint::Length(14),
                Constraint::Length(5),
            ],
        )
        .header(header)
        .block(Block::default().borders(Borders::ALL).title("Despesas por categoria"));
        f.render_widget(table, cols[0]);
    }

    // evolução mensal
    let header = Row::new(vec!["Mês", "Patrimônio (R$)", "Sats"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = series
        .iter()
        .map(|r| {
            Row::new(vec![
                Cell::from(r.month.clone()),
                Cell::from(db::fmt_brl(r.value_cents)),
                Cell::from(fmt_int(r.btc_sats)).style(Style::default().fg(Color::Yellow)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(9),
            Constraint::Length(18),
            Constraint::Length(14),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title("Evolução mensal (12 meses)"));
    f.render_widget(table, cols[1]);
}
