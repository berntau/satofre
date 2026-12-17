use anyhow::Result;
use chrono::{Local, Months, NaiveDate};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Axis, Block, BorderType, Borders, Cell, Chart, Clear, Dataset, GraphType, Padding, Paragraph,
    Row, Table, TableState, Wrap,
};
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
    dividend: String,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Focus {
    Sidebar,
    Main,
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
    focus: Focus,
    sidebar_visible: bool,
    home: bool,
    home_sel: usize,
    home_hits: Vec<Rect>,
    home_hit: Option<Rect>,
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
    report_page: usize,
    evo_months: usize,
    show_help: bool,
    help_scroll: usize,
    tab_hits: Vec<Rect>,
    page_hits: Vec<Rect>,
    list_area: Option<Rect>,
    price: Option<f64>,
    mode: Mode,
    f_account: Option<i64>,
    f_category: Option<String>,
    f_search: String,
    message: Option<String>,
    hide_values: bool,
    db_path: String,
    db_password: Option<String>,
    mcp_port: u16,
    mcp_running: bool,
    mcp_stop: Option<Arc<AtomicBool>>,
    mcp_handle: Option<JoinHandle<()>>,
    db_stamp: Option<(SystemTime, u64)>,
}

fn file_stamp(path: &str) -> Option<(SystemTime, u64)> {
    if path.is_empty() {
        return None;
    }
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl<'a> App<'a> {
    fn new(conn: &'a Connection) -> Result<Self> {
        let mut a = Self {
            conn,
            tab: 0,
            focus: Focus::Main,
            sidebar_visible: false,
            home: true,
            home_sel: 0,
            home_hits: Vec::new(),
            home_hit: None,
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
            report_page: 0,
            evo_months: 24,
            show_help: false,
            help_scroll: 0,
            tab_hits: Vec::new(),
            page_hits: Vec::new(),
            list_area: None,
            price: None,
            mode: Mode::Normal,
            f_account: None,
            f_category: None,
            f_search: String::new(),
            message: None,
            hide_values: false,
            db_path: String::new(),
            db_password: None,
            mcp_port: 5200,
            mcp_running: false,
            mcp_stop: None,
            mcp_handle: None,
            db_stamp: None,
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
        let _ = report::update_snapshots(self.conn);
        if !self.db_path.is_empty() {
            self.db_stamp = file_stamp(&self.db_path);
        }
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

    fn open_tab(&mut self, t: usize) {
        self.home = false;
        self.set_tab(t);
        self.focus = Focus::Main;
    }

    fn go_home(&mut self) {
        self.home = true;
        self.home_sel = 0;
        self.focus = Focus::Main;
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
            dividend: String::new(),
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
            dividend: if a.dividend_per_share > 0.0 {
                trim_float(a.dividend_per_share)
            } else {
                String::new()
            },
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

pub fn toggle_mcp(app: &mut App) {
    if app.mcp_running {
        if let Some(stop) = &app.mcp_stop {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(h) = app.mcp_handle.take() {
            let _ = h.join();
        }
        app.mcp_stop = None;
        app.mcp_running = false;
        app.message = Some("MCP desligado".into());
    } else {
        match crate::mcp::bind(app.mcp_port) {
            Ok(server) => {
                let stop = Arc::new(AtomicBool::new(false));
                let h = crate::mcp::spawn(
                    server,
                    app.db_path.clone(),
                    app.db_password.clone(),
                    stop.clone(),
                );
                app.mcp_stop = Some(stop);
                app.mcp_handle = Some(h);
                app.mcp_running = true;
                app.message = Some(format!("MCP ligado em http://127.0.0.1:{}/mcp", app.mcp_port));
            }
            Err(e) => app.message = Some(format!("MCP: {e}")),
        }
    }
}

pub fn run(conn: &mut Connection, db_path: &str, db_password: Option<String>) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture, SetTitle("satofre"))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(conn)?;
    app.db_path = db_path.to_string();
    app.db_password = db_password;
    app.db_stamp = file_stamp(db_path);
    let res = event_loop(&mut terminal, &mut app);

    // desliga o MCP ao sair
    if let Some(stop) = &app.mcp_stop {
        stop.store(true, Ordering::Relaxed);
    }
    if let Some(h) = app.mcp_handle.take() {
        let _ = h.join();
    }

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()?;
    res
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|f| draw(f, app))?;

        if event::poll(Duration::from_millis(250))? {
            match event::read()? {
                Event::Key(k) => {
                    if k.kind == KeyEventKind::Release {
                        continue;
                    }
                    if handle_key(app, k)? {
                        break;
                    }
                }
                Event::Mouse(m) => {
                    if handle_mouse(app, m)? {
                        break;
                    }
                }
                _ => {}
            }
        }

        // alteração externa (MCP em thread, CLI, outro processo): recarrega sozinho
        let cur = file_stamp(&app.db_path);
        if cur.is_some() && cur != app.db_stamp {
            match app.reload() {
                Ok(_) => {
                    app.db_stamp = cur;
                    app.message = Some("atualizado automaticamente".into());
                }
                Err(_) => {}
            }
        }
    }
    Ok(())
}

fn rect_contains(r: &Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

fn home_items_len() -> usize {
    8
}

/// Executa a ação de um item da tela inicial. Retorna true se deve sair.
fn activate_home_item(app: &mut App, idx: usize) -> bool {
    match idx {
        0..=5 => {
            app.open_tab(idx);
            false
        }
        6 => {
            app.show_help = true;
            app.help_scroll = 0;
            false
        }
        _ => true,
    }
}

fn handle_mouse(app: &mut App, m: MouseEvent) -> Result<bool> {
    if app.show_help {
        match m.kind {
            MouseEventKind::ScrollDown => {
                app.help_scroll = app.help_scroll.saturating_add(2);
            }
            MouseEventKind::ScrollUp => {
                app.help_scroll = app.help_scroll.saturating_sub(2);
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.home {
        let n = home_items_len();
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(i) = app
                    .home_hits
                    .iter()
                    .position(|r| rect_contains(r, m.column, m.row))
                {
                    app.home_sel = i;
                    return Ok(activate_home_item(app, i));
                }
            }
            MouseEventKind::ScrollDown => {
                app.home_sel = (app.home_sel + 1) % n;
            }
            MouseEventKind::ScrollUp => {
                app.home_sel = (app.home_sel + n - 1) % n;
            }
            _ => {}
        }
        return Ok(false);
    }
    if !matches!(app.mode, Mode::Normal) {
        return Ok(false);
    }
    match m.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(r) = app.home_hit {
                if rect_contains(&r, m.column, m.row) {
                    app.go_home();
                    return Ok(false);
                }
            }
            if let Some(i) = app
                .tab_hits
                .iter()
                .position(|r| rect_contains(r, m.column, m.row))
            {
                app.open_tab(i);
                return Ok(false);
            }
            if let Some(i) = app
                .page_hits
                .iter()
                .position(|r| rect_contains(r, m.column, m.row))
            {
                app.report_page = i;
                app.focus = Focus::Main;
                return Ok(false);
            }
            if let Some(area) = app.list_area {
                // linha 0 é a borda superior, linha 1 é o cabeçalho da tabela
                let top = area.y + 2;
                let bottom = area.y + area.height.saturating_sub(1);
                if m.row >= top && m.row < bottom {
                    let idx = app.offset + (m.row - top) as usize;
                    if idx < app.len() {
                        app.sel = idx;
                        app.focus = Focus::Main;
                    }
                }
            }
        }
        MouseEventKind::ScrollDown => {
            if app.tab <= 4 {
                app.focus = Focus::Main;
                app.move_sel(3);
            }
        }
        MouseEventKind::ScrollUp => {
            if app.tab <= 4 {
                app.focus = Focus::Main;
                app.move_sel(-3);
            }
        }
        _ => {}
    }
    Ok(false)
}

/// Teclas com foco no menu lateral. Retorna true para sair.
fn handle_sidebar_key(app: &mut App, code: KeyCode) -> Result<bool> {
    match code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('?') => {
            app.show_help = true;
            app.help_scroll = 0;
        }
        KeyCode::Char('o') => {
            app.hide_values = !app.hide_values;
            app.message = Some(
                if app.hide_values { "valores ocultos" } else { "valores visíveis" }.into(),
            );
        }
        KeyCode::Char('m') => toggle_mcp(app),
        KeyCode::Char('r') => {
            app.reload()?;
            app.message = Some("recarregado".into());
        }
        KeyCode::Char('0') => app.go_home(),
        KeyCode::Char(c @ '1'..='6') => {
            app.open_tab((c as u8 - b'1') as usize);
        }
        // menu lateral: 0=Início, 1..6=abas
        KeyCode::Down | KeyCode::Char('j') => {
            let cur = app.tab + 1;
            if cur < 6 {
                app.home = false;
                app.set_tab(cur);
                app.focus = Focus::Sidebar;
            } else {
                app.go_home();
            }
        }
        KeyCode::Up | KeyCode::Char('k') => {
            let cur = app.tab + 1;
            if cur > 1 {
                app.home = false;
                app.set_tab(cur - 2);
                app.focus = Focus::Sidebar;
            } else {
                app.go_home();
            }
        }
        KeyCode::Home | KeyCode::Char('g') => app.go_home(),
        KeyCode::End | KeyCode::Char('G') => {
            app.home = false;
            app.set_tab(5);
            app.focus = Focus::Sidebar;
        }
        KeyCode::Enter
        | KeyCode::Right
        | KeyCode::Char('l')
        | KeyCode::Tab
        | KeyCode::BackTab
        | KeyCode::Esc => {
            app.focus = Focus::Main;
        }
        _ => {}
    }
    Ok(false)
}

fn handle_home_key(app: &mut App, code: KeyCode) -> Result<bool> {
    let n = home_items_len();
    match code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('?') => {
            app.show_help = true;
            app.help_scroll = 0;
        }
        KeyCode::Char('o') => {
            app.hide_values = !app.hide_values;
        }
        KeyCode::Char('m') => toggle_mcp(app),
        KeyCode::Char('r') => {
            app.reload()?;
        }
        KeyCode::Char('0') => {}
        KeyCode::Char(c @ '1'..='6') => {
            app.open_tab((c as u8 - b'1') as usize);
        }
        KeyCode::Down | KeyCode::Char('j') => app.home_sel = (app.home_sel + 1) % n,
        KeyCode::Up | KeyCode::Char('k') => app.home_sel = (app.home_sel + n - 1) % n,
        KeyCode::Home | KeyCode::Char('g') => app.home_sel = 0,
        KeyCode::End | KeyCode::Char('G') => app.home_sel = n - 1,
        KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
            return Ok(activate_home_item(app, app.home_sel));
        }
        _ => {}
    }
    Ok(false)
}

/// Retorna true se deve sair.
fn handle_key(app: &mut App, k: KeyEvent) -> Result<bool> {
    // Ctrl+C sai de qualquer tela (inclusive formulários e busca)
    if k.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(k.code, KeyCode::Char('c') | KeyCode::Char('C'))
    {
        return Ok(true);
    }
    // Overlay de ajuda: só ?/Esc/q/Enter fecham; j/k/PgUp/PgDn rolam
    if app.show_help {
        match k.code {
            KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => {
                app.show_help = false;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.help_scroll = app.help_scroll.saturating_add(1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.help_scroll = app.help_scroll.saturating_sub(1);
            }
            KeyCode::PageDown => {
                app.help_scroll = app.help_scroll.saturating_add(8);
            }
            KeyCode::PageUp => {
                app.help_scroll = app.help_scroll.saturating_sub(8);
            }
            KeyCode::Home => app.help_scroll = 0,
            KeyCode::End => app.help_scroll = app.help_scroll.saturating_add(999),
            _ => {}
        }
        return Ok(false);
    }
    if app.home {
        return handle_home_key(app, k.code);
    }
    let mode = std::mem::replace(&mut app.mode, Mode::Normal);
    match mode {
        Mode::Normal => {
            if app.sidebar_visible && app.focus == Focus::Sidebar {
                let quit = handle_sidebar_key(app, k.code)?;
                app.mode = Mode::Normal;
                return Ok(quit);
            }
            let mut next = Mode::Normal;
            let mut quit = false;
            match k.code {
                KeyCode::Char('q') => quit = true,
                KeyCode::Char('m') => {
                    toggle_mcp(app);
                }
                KeyCode::Char('o') => {
                    app.hide_values = !app.hide_values;
                    app.message = Some(
                        if app.hide_values { "valores ocultos" } else { "valores visíveis" }.into(),
                    );
                }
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
                    } else if app.sidebar_visible {
                        app.focus = Focus::Sidebar;
                    }
                }
                KeyCode::Tab | KeyCode::BackTab if app.sidebar_visible => {
                    app.focus = Focus::Sidebar;
                }
                KeyCode::Tab => app.set_tab((app.tab + 1) % 6),
                KeyCode::BackTab => app.set_tab((app.tab + 5) % 6),
                KeyCode::Right | KeyCode::Char('l') if app.tab == 5 => {
                    if app.report_page < 5 {
                        app.report_page += 1;
                    }
                }
                KeyCode::Left | KeyCode::Char('h') if app.tab == 5 => {
                    if app.report_page > 0 {
                        app.report_page -= 1;
                    } else if app.sidebar_visible {
                        app.focus = Focus::Sidebar;
                    }
                }
                KeyCode::Left | KeyCode::Char('h') if app.tab == 4 && app.profile_open.is_some() => {
                    app.profile_open = None;
                    app.prof_lines.clear();
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Right | KeyCode::Char('l')
                    if app.tab == 4 && app.profile_open.is_some() => {}
                KeyCode::Right | KeyCode::Char('l')
                    if app.tab == 4 && app.profile_open.is_none() =>
                {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        app.profile_open = Some(p.id);
                        app.prof_lines = db::profile_lines(app.conn, p.id)?;
                        app.sel = 0;
                        app.offset = 0;
                    }
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if !app.sidebar_visible {
                        app.set_tab((app.tab + 1) % 6);
                    }
                }
                KeyCode::Left | KeyCode::Char('h') => {
                    if app.sidebar_visible {
                        app.focus = Focus::Sidebar;
                    } else {
                        app.set_tab((app.tab + 5) % 6);
                    }
                }
                KeyCode::Char('?') => {
                    app.show_help = true;
                    app.help_scroll = 0;
                }
                KeyCode::Char('g') if app.tab <= 4 => app.sel = 0,
                KeyCode::Char('G') if app.tab <= 4 => app.sel = app.len().saturating_sub(1),
                KeyCode::Char('t') if app.tab == 5 && app.report_page == 1 => {
                    const PERIODS: [usize; 4] = [6, 12, 24, 60];
                    let idx = PERIODS
                        .iter()
                        .position(|x| *x == app.evo_months)
                        .unwrap_or(2);
                    app.evo_months = PERIODS[(idx + 1) % PERIODS.len()];
                    app.message = Some(format!("período do gráfico: {} meses", app.evo_months));
                }
                KeyCode::Char('0') => app.go_home(),
                KeyCode::Char(c @ '1'..='6') => {
                    app.open_tab((c as u8 - b'1') as usize);
                }
                KeyCode::Down | KeyCode::Char('j') => app.move_sel(1),
                KeyCode::Up | KeyCode::Char('k') => app.move_sel(-1),
                KeyCode::PageDown if app.tab == 5 => {
                    app.report_page = (app.report_page + 1) % 6;
                }
                KeyCode::PageUp if app.tab == 5 => {
                    app.report_page = (app.report_page + 5) % 6;
                }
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
                KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.f_search.clear();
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
                    f.focus = (f.focus + 1) % 6;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 5) % 6;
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
                    5 => {
                        f.dividend.pop();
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
                                5 => f.dividend.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            2 => f.quantity.push(c),
                            3 => f.price.push(c),
                            4 => f.currency.push(c),
                            5 => f.dividend.push(c),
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
    let dividend: f64 = if f.dividend.trim().is_empty() {
        0.0
    } else {
        f.dividend
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| anyhow::anyhow!("dividendo inválido (ex.: 0.0502)"))?
    };
    if dividend < 0.0 || !dividend.is_finite() {
        anyhow::bail!("dividendo inválido");
    }
    let kind = ASSET_KINDS[f.kind_idx.min(ASSET_KINDS.len() - 1)];
    if let Some(id) = f.editing_id {
        db::update_asset(app.conn, id, &name, kind, quantity, price, &currency, dividend)?;
    } else {
        db::insert_asset(app.conn, &name, kind, quantity, price, &currency, dividend)?;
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
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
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

// ------------------------------- tema -------------------------------
const BG: Color = Color::Rgb(13, 17, 23);
const PANEL: Color = Color::Rgb(22, 27, 34);
const BORDER: Color = Color::Rgb(48, 54, 61);
const ACCENT: Color = Color::Rgb(247, 147, 26);
const GREEN: Color = Color::Rgb(63, 185, 80);
const RED: Color = Color::Rgb(248, 81, 73);
const MUTED: Color = Color::Rgb(139, 148, 158);
const TEXT: Color = Color::Rgb(230, 237, 243);
const DIM: Color = Color::Rgb(72, 79, 88);
const SELBG: Color = Color::Rgb(48, 54, 61);

// Ícones Unicode universais (BMP, sem Private Use Area / Nerd Font):
// aparecem em qualquer terminal/fonte com fallback de símbolos do sistema.
const ICON_HOME: &str = "⌂"; // casa
const ICON_RESUMO: &str = "▦"; // grade / dashboard
const ICON_TX: &str = "⇄"; // troca / transações
const ICON_FIXOS: &str = "↻"; // recorrente
const ICON_ATIVOS: &str = "◈"; // gema / ativos
const ICON_PRECO: &str = "₿"; // bitcoin
const ICON_RELATORIOS: &str = "◔"; // gráfico
const ICON_HELP: &str = "?";
const ICON_QUIT: &str = "✕";
const ICON_BOLT: &str = "↯";
const TAB_ICONS: [&str; 6] = [
    ICON_RESUMO,
    ICON_TX,
    ICON_FIXOS,
    ICON_ATIVOS,
    ICON_PRECO,
    ICON_RELATORIOS,
];

// Logotipo em blocos (estilo ANSI Shadow, 6 linhas x 64 colunas)
const LOGO_LINES: [&str; 6] = [
    "███████╗  █████╗  ████████╗  ██████╗  ███████╗ ██████╗  ███████╗",
    "██╔════╝ ██╔══██╗ ╚══██╔══╝ ██╔═══██╗ ██╔════╝ ██╔══██╗ ██╔════╝",
    "╚█████╗  ███████║    ██║    ██║   ██║ █████╗   ██████╔╝ █████╗  ",
    " ╚═══██╗ ██╔══██║    ██║    ██║   ██║ ██╔══╝   ██╔══██╗ ██╔══╝  ",
    "███████║ ██║  ██║    ██║    ╚██████╔╝ ██║      ██║  ██║ ███████╗",
    "╚══════╝ ╚═╝  ╚═╝    ╚═╝     ╚═════╝  ╚═╝      ╚═╝  ╚═╝ ╚══════╝",
];

fn v_brl(hide: bool, cents: i64) -> String {
    if hide { "••••••".to_string() } else { db::fmt_brl(cents) }
}

fn v_amt(hide: bool, kind: &str, amount: i64) -> String {
    if hide { "••••••".to_string() } else { db::fmt_amount(kind, amount) }
}

fn v_int(hide: bool, n: i64) -> String {
    if hide { "••••••".to_string() } else { fmt_int(n) }
}

fn panel_block(title: &str) -> Block<'static> {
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

fn cell_r(s: String, style: Style) -> Cell<'static> {
    Cell::from(Text::from(
        Line::from(Span::styled(s, style)).alignment(Alignment::Right),
    ))
}

fn hdr(cols: &[(&'static str, bool)]) -> Row<'static> {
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

fn label_span(label: &str, focused: bool) -> Span<'static> {
    let style = if focused {
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(MUTED)
    };
    Span::styled(format!("{:<14}", label), style)
}

fn input_span(value: &str, focused: bool, is_text: bool) -> Span<'static> {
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

fn price_change_pct(conn: &rusqlite::Connection) -> Option<f64> {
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

fn sidebar_width(width: u16) -> u16 {
    if width >= 116 {
        22
    } else if width >= 110 {
        20
    } else {
        0
    }
}


fn home_logo_line(line: &str) -> Line<'static> {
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

fn home_menu_line(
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

fn draw_home(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Block::default().style(Style::default().bg(BG).fg(TEXT)), area);
    let items: [(&str, &str, &str); 8] = [
        (ICON_RESUMO, "Resumo", "1"),
        (ICON_TX, "Transações", "2"),
        (ICON_FIXOS, "Fixos", "3"),
        (ICON_ATIVOS, "Ativos", "4"),
        (ICON_PRECO, "Preço Médio", "5"),
        (ICON_RELATORIOS, "Relatórios", "6"),
        (ICON_HELP, "Ajuda", "?"),
        (ICON_QUIT, "Sair", "q"),
    ];
    let show_logo = area.width >= 70 && area.height >= 20;
    let logo_h: u16 = if show_logo { 6 } else { 1 };
    let block_h: u16 = logo_h + 1 + 2 + 8 + 2 + 1;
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
    y += 8 + 2;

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
}

fn draw_sidebar(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw(f: &mut Frame, app: &mut App) {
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
                    let usd_cents = ((p / fx) * 100.0).round() as i64;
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

    // ---------- modal / popups
    match &app.mode {
        Mode::TxForm(fm) => draw_tx_form(f, app, fm),
        Mode::AccForm(fm) => draw_acc_form(f, fm),
        Mode::FixedForm(fm) => draw_fixed_form(f, app, fm),
        Mode::AssetForm(fm) => draw_asset_form(f, app, fm),
        Mode::ProfileForm(fm) => draw_profile_form(f, fm),
        Mode::LineForm(fm) => draw_line_form(f, fm),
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

fn footer_hints(app: &App) -> &'static str {
    match &app.mode {
        Mode::Normal if app.sidebar_visible && app.focus == Focus::Sidebar => {
            "↑↓/j k muda de aba · Enter/→/Tab abre a aba à direita · 1–6 direto · o ocultar · m MCP"
        }
        Mode::Normal if !app.sidebar_visible && app.tab == 0 => {
            "n nova conta · a nova transação · ↑↓ contas · o ocultar · m MCP · Tab abas"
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
            "n nova conta · a nova transação · ↑↓ contas · o ocultar · m MCP · Tab menu"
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
            "a nova linha · e editar · d excluir · Esc/← voltar aos perfis"
        }
        Mode::Normal if app.tab == 4 => {
            "a novo perfil · e renomear · d excluir · Enter/→ abrir perfil"
        }
        Mode::Normal if app.tab == 5 && app.report_page == 1 => {
            "h l ← → · PgUp/PgDn páginas · t período · [ ] mês · Tab menu"
        }
        Mode::Normal if app.tab == 5 => {
            "h l ← → · PgUp/PgDn páginas · [ ] mês · Tab menu"
        }
        Mode::Normal => {
            if app.sidebar_visible {
                "Tab menu · ↑↓ rolar · r recarregar · m MCP"
            } else {
                "Tab abas · ↑↓ rolar · r recarregar · m MCP"
            }
        }
        Mode::Search => "digite para filtrar · Enter confirmar · Esc limpar · Ctrl+U apagar",
        _ => "Tab/↑↓ campos · ←→ opções · Ctrl+U limpar · Enter salvar · Esc cancelar",
    }
}

fn help_key(k: &str, desc: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("  {:<15}", k),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(desc.to_string(), Style::default().fg(TEXT)),
    ])
}

fn help_head(t: &str) -> Line<'static> {
    Line::from(Span::styled(
        t.to_string(),
        Style::default().fg(MUTED).add_modifier(Modifier::BOLD),
    ))
}

fn help_plain(t: &str) -> Line<'static> {
    Line::from(Span::styled(format!("  {t}"), Style::default().fg(TEXT)))
}

fn current_tab_help(app: &App) -> Vec<(&'static str, &'static str)> {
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
            ("t", "período do gráfico (em Patrimônio)"),
        ],
        _ => vec![],
    }
}

fn draw_help(f: &mut Frame, app: &mut App) {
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
    right.push(help_plain("j/k ou ↑↓ escolhe · Enter/→ abre · 1–6 atalho"));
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

fn draw_dashboard(f: &mut Frame, app: &mut App, area: Rect) {
    let hide = app.hide_values;
    let (total_cents, total_sats) = app.totals();
    let t = report::totals_now(app.conn);
    let rows_l = Layout::vertical([Constraint::Length(5), Constraint::Min(3)]).split(area);

    let mut hero: Vec<Line> = Vec::new();
    hero.push(Line::from(Span::styled("Patrimônio", Style::default().fg(MUTED))));
    hero.push(Line::from(vec![
        Span::styled(
            v_brl(hide, total_cents),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("   "),
        Span::styled(format!("≈ {} sats", v_int(hide, total_sats)), Style::default().fg(TEXT)),
    ]));
    let mut det = vec![
        Span::styled("contas ", Style::default().fg(DIM)),
        Span::styled(db::fmt_brl(t.fiat_cents), Style::default().fg(TEXT)),
        Span::styled("   ativos ", Style::default().fg(DIM)),
        Span::styled(db::fmt_brl(t.assets_cents), Style::default().fg(TEXT)),
    ];
    if let Some(p) = app.price {
        det.push(Span::styled("   BTC ", Style::default().fg(DIM)));
        det.push(Span::styled(
            db::fmt_brl((p * 100.0).round() as i64),
            Style::default().fg(TEXT),
        ));
    }
    hero.push(Line::from(det));
    let hero_block = panel_block("visão geral");
    let hero_inner = hero_block.inner(rows_l[0]);
    f.render_widget(hero_block, rows_l[0]);
    f.render_widget(Paragraph::new(hero), hero_inner);

    let cols = Layout::horizontal([Constraint::Percentage(48), Constraint::Percentage(52)]).split(rows_l[1]);
    app.list_area = Some(cols[0]);

    // contas
    if app.accounts.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhuma conta — tecle n para criar.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block("contas"));
        f.render_widget(p, cols[0]);
    } else {
        let visible = cols[0].height.saturating_sub(4) as usize;
        if app.sel < app.offset {
            app.offset = app.sel;
        }
        if visible > 1 && app.sel >= app.offset + visible - 1 {
            app.offset = app.sel + 2 - visible;
        }
        let rows: Vec<Row> = app
            .accounts
            .iter()
            .map(|a| {
                let (bal_style, cur) = if a.kind == "btc" {
                    (Style::default().fg(ACCENT), "BTC".to_string())
                } else {
                    (Style::default().fg(TEXT), a.currency.clone())
                };
                Row::new(vec![
                    Cell::from(Span::styled(a.name.clone(), Style::default().fg(TEXT))),
                    Cell::from(Span::styled(cur, Style::default().fg(DIM))),
                    cell_r(db::fmt_amount(&a.kind, a.balance), bal_style.add_modifier(Modifier::BOLD)),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Min(14),
                Constraint::Length(5),
                Constraint::Length(18),
            ],
        )
        .header(hdr(&[("Conta", false), ("Moeda", false), ("Saldo", true)]))
        .block(panel_block("contas"))
        .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
        let sel = if app.accounts.is_empty() { None } else { Some(app.sel) };
        let mut st = TableState::default().with_selected(sel);
        *st.offset_mut() = app.offset;
        f.render_stateful_widget(table, cols[0], &mut st);
    }

    // evolução (gráfico com eixos e rótulos) + últimos meses
    let end_month = Local::now().format("%Y-%m").to_string();
    let series = report::monthly_series(app.conn, &end_month, 12).unwrap_or_default();
    let known: Vec<&report::MonthRow> = series.iter().filter(|r| r.value_cents >= 0).collect();
    let mut title = "evolução · 12 meses (R$)".to_string();
    if known.len() >= 2 {
        let first = known[0].value_cents;
        let last = known[known.len() - 1].value_cents;
        if first > 0 {
            let pct = (last as f64 / first as f64 - 1.0) * 100.0;
            title.push_str(&format!(" · {pct:+.1}%"));
        }
    }
    if cols[1].height >= 20 {
        let rc = Layout::vertical([Constraint::Min(10), Constraint::Length(9)]).split(cols[1]);
        draw_wealth_chart(f, rc[0], &title, &series, hide);
        let last6: Vec<&report::MonthRow> = series.iter().rev().take(6).collect();
        let rows: Vec<Row> = last6
            .iter()
            .rev()
            .map(|r| {
                let v = if r.value_cents < 0 {
                    "—".to_string()
                } else {
                    v_brl(hide, r.value_cents)
                };
                let st = if r.btc_sats < 0 {
                    "—".to_string()
                } else {
                    fmt_int(r.btc_sats)
                };
                Row::new(vec![
                    Cell::from(Span::styled(r.month.clone(), Style::default().fg(MUTED))),
                    cell_r(v, Style::default().fg(TEXT)),
                    cell_r(st, Style::default().fg(ACCENT)),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Length(9),
                Constraint::Length(15),
                Constraint::Length(12),
            ],
        )
        .header(hdr(&[("Mês", false), ("Patrimônio (R$)", true), ("Sats", true)]))
        .block(panel_block("últimos 6 meses"));
        f.render_widget(table, rc[1]);
    } else {
        draw_wealth_chart(f, cols[1], &title, &series, hide);
    }
}

fn month_short(m: &str) -> String {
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

fn fmt_axis_reais(v: f64) -> String {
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
fn draw_wealth_chart(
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

fn draw_transactions(f: &mut Frame, app: &mut App, area: Rect) {
    let searching = matches!(app.mode, Mode::Search);
    let show_bar = searching || app.has_filter();
    let area = if show_bar {
        let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).split(area);
        draw_tx_filter_bar(f, app, chunks[0], searching);
        app.list_area = Some(chunks[1]);
        chunks[1]
    } else {
        app.list_area = Some(area);
        area
    };
    let visible = area.height.saturating_sub(4) as usize;
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    if visible > 1 && app.sel >= app.offset + visible - 1 {
        app.offset = app.sel + 2 - visible;
    }

    let title = if show_bar {
        "Transações".to_string()
    } else {
        format!("Transações · {} de {}", app.view.len(), app.txs.len())
    };

    if app.view.is_empty() {
        let msg = if app.txs.is_empty() {
            "Nenhuma transação — tecle a para lançar a primeira."
        } else if searching {
            "Nenhuma transação com essa busca — ajuste o texto ou Esc para limpar."
        } else {
            "Nenhuma transação com esses filtros — tecle x para limpar."
        };
        let p = Paragraph::new(Span::styled(msg, Style::default().fg(MUTED))).block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }

    let rows: Vec<Row> = app
        .view
        .iter()
        .map(|t| {
            let (desc_style, muted_style, val_style) = if t.excluded {
                (Style::default().fg(DIM), Style::default().fg(DIM), Style::default().fg(DIM))
            } else {
                (
                    Style::default().fg(TEXT),
                    Style::default().fg(MUTED),
                    Style::default().fg(if t.amount < 0 { RED } else { GREEN }),
                )
            };
            Row::new(vec![
                Cell::from(Span::styled(t.date.clone(), Style::default().fg(if t.excluded { DIM } else { MUTED }))),
                Cell::from(Span::styled(trunc(&t.description, 40), desc_style)),
                Cell::from(Span::styled(t.category.clone(), muted_style)),
                cell_r(db::fmt_amount(&t.kind, t.amount), val_style),
                Cell::from(Span::styled(t.account.clone(), muted_style)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(11),
            Constraint::Min(28),
            Constraint::Length(16),
            Constraint::Length(16),
            Constraint::Length(13),
        ],
    )
    .header(hdr(&[
        ("Data", false),
        ("Descrição", false),
        ("Categoria", false),
        ("Valor", true),
        ("Conta", false),
    ]))
    .block(panel_block(&title))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));

    let sel = if app.view.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

fn draw_tx_filter_bar(f: &mut Frame, app: &App, area: Rect, searching: bool) {
    let mut spans: Vec<Span> = vec![Span::raw(" ")];
    spans.push(Span::styled(
        " / ",
        Style::default()
            .fg(if searching { ACCENT } else { MUTED })
            .add_modifier(Modifier::BOLD),
    ));
    if searching {
        if app.f_search.is_empty() {
            spans.push(Span::styled(
                " buscar descrição, categoria ou conta…▏ ".to_string(),
                Style::default().fg(MUTED).bg(SELBG),
            ));
        } else {
            spans.push(Span::styled(
                format!(" {}▏ ", app.f_search),
                Style::default().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD),
            ));
        }
    } else if !app.f_search.is_empty() {
        spans.push(Span::styled(
            format!(" busca: \"{}\" ", app.f_search),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    } else {
        spans.push(Span::styled(" buscar… ", Style::default().fg(DIM)));
    }
    spans.push(Span::raw("  "));
    if let Some(id) = app.f_account {
        if let Some(a) = app.accounts_lite.iter().find(|a| a.id == id) {
            spans.push(Span::styled("conta: ", Style::default().fg(MUTED)));
            spans.push(Span::styled(
                format!("{} ×", trunc(&a.name, 18)),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::raw("   "));
        }
    }
    if let Some(c) = &app.f_category {
        spans.push(Span::styled("categoria: ", Style::default().fg(MUTED)));
        spans.push(Span::styled(
            format!("{} ×", trunc(c, 18)),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw("   "));
    }
    let filtered = app.view.len() != app.txs.len();
    spans.push(Span::styled(
        format!("{} de {} transações", app.view.len(), app.txs.len()),
        Style::default().fg(if filtered { ACCENT } else { DIM }),
    ));
    if !searching && app.has_filter() {
        spans.push(Span::styled("  ·  x limpar", Style::default().fg(DIM)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_fixed(f: &mut Frame, app: &mut App, area: Rect) {
    app.list_area = Some(area);
    let visible = area.height.saturating_sub(4) as usize;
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
        let p = Paragraph::new(Span::styled(
            "Nenhuma despesa fixa — tecle a para criar.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }

    let rows: Vec<Row> = app
        .fixed
        .iter()
        .map(|x| {
            let paid = app.fixed_paid.contains_key(&x.id);
            let (status_txt, status_color) = if !x.enabled {
                ("inativa", DIM)
            } else if paid {
                ("● pago", GREEN)
            } else {
                ("○ pendente", ACCENT)
            };
            let dim = !x.enabled;
            let name_style = Style::default().fg(if dim { DIM } else { TEXT });
            let muted = Style::default().fg(if dim { DIM } else { MUTED });
            Row::new(vec![
                Cell::from(Span::styled(status_txt, Style::default().fg(status_color))),
                Cell::from(Span::styled(trunc(&x.name, 26), name_style)),
                cell_r(format!("{:02}", x.day), muted),
                cell_r(
                    db::fmt_amount(&x.account_kind, x.amount),
                    if dim { Style::default().fg(DIM) } else { Style::default().fg(TEXT).add_modifier(Modifier::BOLD) },
                ),
                Cell::from(Span::styled(x.account_name.clone(), muted)),
                Cell::from(Span::styled(x.category_name.clone(), muted)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(11),
            Constraint::Min(20),
            Constraint::Length(4),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
        ],
    )
    .header(hdr(&[
        ("Status", false),
        ("Nome", false),
        ("Dia", true),
        ("Valor", true),
        ("Conta", false),
        ("Categoria", false),
    ]))
    .block(panel_block(&title))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));

    let sel = if app.fixed.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

fn draw_assets(f: &mut Frame, app: &mut App, area: Rect) {
    app.list_area = Some(area);
    let visible = area.height.saturating_sub(4) as usize;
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
        let p = Paragraph::new(Span::styled(
            "Nenhum ativo — tecle a para adicionar (ações, cripto, ETF...).",
            Style::default().fg(MUTED),
        ))
        .block(panel_block(&title));
        f.render_widget(p, area);
        return;
    }
    let rows: Vec<Row> = app
        .assets
        .iter()
        .map(|a| {
            let muted = Style::default().fg(MUTED);
            Row::new(vec![
                Cell::from(Span::styled(a.name.clone(), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))),
                Cell::from(Span::styled(a.kind.clone(), muted)),
                cell_r(trim_float(a.quantity), muted),
                cell_r(format!("{} {:.2}", a.currency, a.price), muted),
                cell_r(
                    format!("{} {:.2}", a.currency, a.quantity * a.price),
                    Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
                ),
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
            Constraint::Length(16),
        ],
    )
    .header(hdr(&[
        ("Ativo", false),
        ("Tipo", false),
        ("Qtd", true),
        ("Preço", true),
        ("Valor", true),
    ]))
    .block(panel_block(&title))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
    let (div_brl, div_sats) = report::daily_dividend(app.conn);
    let chunks = if div_brl > 0.0 {
        Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).split(area)
    } else {
        Layout::vertical([Constraint::Min(3), Constraint::Length(0)]).split(area)
    };
    let sel = if app.assets.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, chunks[0], &mut st);
    if div_brl > 0.0 {
        let mut spans = vec![
            Span::styled("Dividendos estimados  ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{} / dia", v_brl(false, (div_brl * 100.0).round() as i64)),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            ),
        ];
        if let Some(sats) = div_sats {
            let daily = sats.round() as i64;
            spans.push(Span::styled("  ≈  ", Style::default().fg(DIM)));
            spans.push(Span::styled(
                format!("{} sats / dia", fmt_int(daily)),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(
                    "   (≈ {} sats/mês · {} /mês)",
                    fmt_int(daily * 30),
                    v_brl(false, (div_brl * 100.0 * 30.0).round() as i64)
                ),
                Style::default().fg(MUTED),
            ));
        } else {
            spans.push(Span::styled(
                "   (defina o preço do BTC para ver em sats)",
                Style::default().fg(DIM),
            ));
        }
        let p = Paragraph::new(Line::from(spans)).block(panel_block("renda estimada"));
        f.render_widget(p, chunks[1]);
    }
}

fn draw_profiles(f: &mut Frame, app: &mut App, area: Rect) {
    let visible = area.height.saturating_sub(4) as usize;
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
            Span::styled("Sats  ", Style::default().fg(MUTED)),
            Span::styled(
                fmt_int(qty),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::raw("     "),
            Span::styled("Custo  ", Style::default().fg(MUTED)),
            Span::styled(
                db::fmt_brl(cost),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::raw("     "),
            Span::styled("Média  ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{}/BTC", db::fmt_brl(avg_cpb.round() as i64)),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
        ])];
        if let Some(pr) = price {
            let pct = if avg_brl > 0.0 {
                (pr / avg_brl - 1.0) * 100.0
            } else {
                0.0
            };
            let value_brl = qty as f64 / 1e8 * pr;
            let result = value_brl - cost as f64 / 100.0;
            let color = if pct >= 0.0 { GREEN } else { RED };
            sum_lines.push(Line::from(vec![
                Span::styled("Atual  ", Style::default().fg(MUTED)),
                Span::styled(
                    format!("{}/BTC", db::fmt_brl((pr * 100.0).round() as i64)),
                    Style::default().fg(TEXT),
                ),
                Span::raw("     "),
                Span::styled("Resultado  ", Style::default().fg(MUTED)),
                Span::styled(
                    format!("{pct:+.1}%  (R$ {result:+.2})"),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
            ]));
        } else {
            sum_lines.push(Line::from(Span::styled(
                "sem preço do BTC — use: satofre price AAAA-MM-DD valor",
                Style::default().fg(DIM),
            )));
        }
        let chunks = Layout::vertical([Constraint::Length(4), Constraint::Min(3)]).split(area);
        let head_block = panel_block(&format!("Preço Médio › {pname}"));
        let head_inner = head_block.inner(chunks[0]);
        f.render_widget(head_block, chunks[0]);
        f.render_widget(Paragraph::new(sum_lines), head_inner);

        if app.prof_lines.is_empty() {
            let p = Paragraph::new(Span::styled(
                "Sem linhas — tecle a para adicionar uma compra, venda ou posição inicial.",
                Style::default().fg(MUTED),
            ))
            .block(panel_block("linhas"));
            f.render_widget(p, chunks[1]);
            return;
        }
        let rows: Vec<Row> = app
            .prof_lines
            .iter()
            .map(|l| {
                Row::new(vec![
                    Cell::from(Span::styled(l.date.clone(), Style::default().fg(MUTED))),
                    Cell::from(Span::styled(line_kind_label(&l.kind), Style::default().fg(MUTED))),
                    cell_r(fmt_int(l.quantity), Style::default().fg(ACCENT)),
                    cell_r(db::fmt_brl(l.amount), Style::default().fg(TEXT)),
                    Cell::from(Span::styled(l.comment.clone(), Style::default().fg(MUTED))),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Length(11),
                Constraint::Length(15),
                Constraint::Length(12),
                Constraint::Length(14),
                Constraint::Min(16),
            ],
        )
        .header(hdr(&[
            ("Data", false),
            ("Tipo", false),
            ("Sats", true),
            ("Valor (R$)", true),
            ("Comentário", false),
        ]))
        .block(panel_block(&format!("linhas ({})", app.prof_lines.len())))
        .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
        app.list_area = Some(chunks[1]);
        let sel = if app.prof_lines.is_empty() { None } else { Some(app.sel) };
        let mut st = TableState::default().with_selected(sel);
        *st.offset_mut() = app.offset;
        f.render_stateful_widget(table, chunks[1], &mut st);
        return;
    }

    if app.profiles.is_empty() {
        let p = Paragraph::new(Span::styled(
            "Nenhum perfil — tecle a para criar (ex.: Bitcoin) e cadastrar suas compras.",
            Style::default().fg(MUTED),
        ))
        .block(panel_block("Preço Médio"));
        f.render_widget(p, area);
        return;
    }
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
                    if pct >= 0.0 { GREEN } else { RED },
                )
            }
            _ => ("—".to_string(), "—".to_string(), DIM),
        };
        rows.push(Row::new(vec![
            Cell::from(Span::styled(
                p.name.clone(),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            )),
            cell_r(fmt_int(qty), Style::default().fg(ACCENT)),
            cell_r(db::fmt_brl(cost), Style::default().fg(TEXT)),
            cell_r(db::fmt_brl(avg_cpb.round() as i64), Style::default().fg(MUTED)),
            cell_r(atual, Style::default().fg(MUTED)),
            cell_r(res, Style::default().fg(color).add_modifier(Modifier::BOLD)),
        ]));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Min(16),
            Constraint::Length(12),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(10),
        ],
    )
    .header(hdr(&[
        ("Perfil", false),
        ("Sats", true),
        ("Custo", true),
        ("Média", true),
        ("Atual", true),
        ("Resultado", true),
    ]))
    .block(panel_block(&format!("Preço Médio · {}", app.profiles.len())))
    .row_highlight_style(Style::default().bg(SELBG).add_modifier(Modifier::BOLD));
    app.list_area = Some(area);
    let sel = if app.profiles.is_empty() { None } else { Some(app.sel) };
    let mut st = TableState::default().with_selected(sel);
    *st.offset_mut() = app.offset;
    f.render_stateful_widget(table, area, &mut st);
}

fn indicator_color(zone: &str) -> Color {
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
fn draw_card(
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

fn draw_reports(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw_reports_resumo(
    f: &mut Frame,
    app: &mut App,
    area: Rect,
    t: &report::Totals,
    price: f64,
    ath: &Option<report::AthInfo>,
    stats: &Option<report::Statistics>,
    sm: &report::StackMetrics,
) {
    let hide = app.hide_values;
    let fiat = t.fiat_cents;
    let assets = t.assets_cents;
    let sats = t.btc_sats;
    let btc_brl_cents = (sats as f64 / 1e8 * price * 100.0).round() as i64;
    let fx_usd = report::fx_rate(app.conn, "USD").filter(|r| *r > 0.0);
    let usd_fmt = |reais: f64| -> String {
        db::fmt_brl((reais * 100.0).round() as i64).replacen("R$", "US$", 1)
    };
    let total_usd = fx_usd.map(|r| t.total_brl_cents as f64 / 100.0 / r);
    let pct_btc = if t.total_brl_cents > 0 {
        btc_brl_cents as f64 / t.total_brl_cents as f64 * 100.0
    } else {
        0.0
    };

    // ---- Patrimônio
    let pat_rows: Vec<(String, String, Option<Color>)> = vec![
        (
            "Total (em BTC)".into(),
            format!("≈ {} sats", v_int(hide, t.total_sats)),
            Some(ACCENT),
        ),
        (
            "Total (em R$)".into(),
            v_brl(hide, t.total_brl_cents),
            Some(ACCENT),
        ),
        (
            "Total (em USD)".into(),
            total_usd
                .map(|v| if hide { "••••••".into() } else { usd_fmt(v) })
                .unwrap_or_else(|| "—".into()),
            None,
        ),
        (
            "BTC".into(),
            format!("{} sats", fmt_int(sats)),
            None,
        ),
        (
            "Preço do BTC".into(),
            db::fmt_brl((price * 100.0).round() as i64),
            None,
        ),
        ("Contas (fiat)".into(), db::fmt_brl(fiat), None),
        ("Ativos".into(), db::fmt_brl(assets), None),
        ("% em BTC".into(), format!("{:.1}%", pct_btc), None),
    ];
    let pat_title = "◈ Patrimônio".to_string();

    // ---- ATH
    let ath_rows: Vec<(String, String, Option<Color>)> = if let Some(a) = ath {
        let diff_color = if a.decline_pct >= 0.0 { GREEN } else { RED };
        vec![
            (
                "Máxima histórica".into(),
                db::fmt_brl(a.ath_cents),
                Some(ACCENT),
            ),
            ("Data".into(), a.ath_date.clone(), None),
            (
                "Diferença atual".into(),
                format!("{:+.1}%", a.decline_pct),
                Some(diff_color),
            ),
            (
                "Maior queda".into(),
                format!("{:.1}% em {}", a.max_drawdown_pct, a.max_drawdown_date),
                Some(RED),
            ),
            ("Dias submerso".into(), format!("{}", a.days_under_water), None),
            (
                "Preço BTC p/ ATH".into(),
                a.btc_price_to_ath
                    .map(|p| db::fmt_brl((p * 100.0).round() as i64))
                    .unwrap_or_else(|| "—".into()),
                None,
            ),
        ]
    } else {
        vec![("Máxima histórica".into(), "—".into(), Some(DIM))]
    };

    // ---- Stack
    let stack_rows: Vec<(String, String, Option<Color>)> = {
        let mut rows = vec![
            (
                "Stack atual".into(),
                format!("{} sats", fmt_int(sm.sats)),
                Some(ACCENT),
            ),
            (
                "% do supply".into(),
                format!("{:.8}%", sm.pct_supply),
                None,
            ),
            (
                "Ranking global".into(),
                format!("até {}", fmt_int(sm.people_same_stack)),
                None,
            ),
        ];
        if let Some(a) = ath {
            rows.push((
                "Stack máximo".into(),
                format!("{} sats", fmt_int(a.max_stack)),
                None,
            ));
            rows.push(("Data do máximo".into(), a.max_stack_date.clone(), None));
            let c = if a.stack_decline_pct >= 0.0 { GREEN } else { RED };
            rows.push((
                "Queda do máximo".into(),
                format!("{:+.1}%", a.stack_decline_pct),
                Some(c),
            ));
        }
        rows
    };

    // ---- Estatísticas
    let stats_rows: Vec<(String, String, Option<Color>)> = if let Some(st) = stats {
        vec![
            (
                "Mediana despesas (12m)".into(),
                db::fmt_brl(st.median_expenses_cents),
                None,
            ),
            (
                "Mediana em sats (12m)".into(),
                st.median_sats
                    .map(|v| format!("{} sats", fmt_int(v)))
                    .unwrap_or_else(|| "—".into()),
                None,
            ),
            (
                "Cobertura (meses)".into(),
                format!("{:.1}", st.coverage_months),
                None,
            ),
            (
                "Evolução YoY".into(),
                st.yoy_pct
                    .map(|y| format!("{y:+.1}%"))
                    .unwrap_or_else(|| "—".into()),
                st.yoy_pct.map(|y| if y >= 0.0 { RED } else { GREEN }),
            ),
        ]
    } else {
        vec![("Estatísticas".into(), "—".into(), Some(DIM))]
    };

    // ---- Burn rate
    let burn_rows: Vec<(String, String, Option<Color>)> =
        if let Ok(b) = report::burn_rate(app.conn, &app.report_month) {
            let proj = match b.projected_cents {
                Some(p) => db::fmt_brl(p),
                None => "a partir do dia 5".into(),
            };
            vec![
                (
                    "Gasto até agora".into(),
                    db::fmt_brl(b.spent_cents),
                    None,
                ),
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
                    b.vs_median_pct
                        .map(|v| if v >= 0.0 { RED } else { GREEN }),
                ),
            ]
        } else {
            vec![("Taxa de queima".into(), "—".into(), Some(DIM))]
        };

    // ---- Simulados
    let sim_rows: Vec<(String, String, Option<Color>)> = if price > 0.0 {
        [0.5f64, 0.75, 1.5, 2.0]
            .iter()
            .map(|f| {
                let sim_price = price * f;
                let total = fiat
                    + assets
                    + (sats as f64 / 1e8 * sim_price * 100.0).round() as i64;
                (
                    format!("{:.0}% · BTC {}", f * 100.0, fmt_axis_reais(sim_price)),
                    v_brl(hide, total),
                    None,
                )
            })
            .collect()
    } else {
        vec![("Preços simulados".into(), "—".into(), Some(DIM))]
    };

    // ---- Indicadores (resumo: 4 primeiros locais)
    let inds = report::indicators(app.conn);
    let mut ind_rows: Vec<(String, String, Option<Color>)> = Vec::new();
    for ind in inds.iter().take(7) {
        let val = if ind.available {
            format!("{} · {}", ind.value, ind.zone)
        } else {
            "—".to_string()
        };
        let col = if ind.available {
            Some(indicator_color(&ind.zone))
        } else {
            Some(DIM)
        };
        ind_rows.push((ind.name.to_string(), val, col));
    }

    let full = area.height >= 31;
    if full {
        let rows = Layout::vertical([
            Constraint::Length(24),
            Constraint::Length(1),
            Constraint::Min(6),
        ])
        .split(area);
        let cols =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(rows[0]);
        let left = Layout::vertical([
            Constraint::Length(9),
            Constraint::Length(1),
            Constraint::Length(7),
            Constraint::Length(1),
            Constraint::Length(6),
        ])
        .split(cols[0]);
        let right = Layout::vertical([
            Constraint::Length(8),
            Constraint::Length(1),
            Constraint::Length(8),
            Constraint::Length(1),
            Constraint::Length(6),
        ])
        .split(cols[1]);
        draw_card(f, left[0], &pat_title, &pat_rows);
        draw_card(f, right[0], "◔ Sua máxima histórica", &ath_rows);
        draw_card(
            f,
            left[2],
            &format!("Taxa de queima · {}", app.report_month),
            &burn_rows,
        );
        draw_card(f, right[2], "▤ Seu stack", &stack_rows);
        draw_card(f, left[4], "Preços simulados", &sim_rows);
        draw_card(f, right[4], "Estatísticas", &stats_rows);
        draw_card(f, rows[2], "Indicadores · mercado BTC", &ind_rows);
    } else {
        // terminal baixo: grade compacta com os 6 cards principais
        let cols =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(area);
        let left = Layout::vertical([
            Constraint::Percentage(36),
            Constraint::Percentage(32),
            Constraint::Percentage(32),
        ])
        .split(cols[0]);
        let right = Layout::vertical([
            Constraint::Percentage(36),
            Constraint::Percentage(32),
            Constraint::Percentage(32),
        ])
        .split(cols[1]);
        draw_card(f, left[0], &pat_title, &pat_rows);
        draw_card(f, right[0], "◔ Sua máxima histórica", &ath_rows);
        draw_card(
            f,
            left[1],
            &format!("Taxa de queima · {}", app.report_month),
            &burn_rows,
        );
        draw_card(f, right[1], "▤ Seu stack", &stack_rows);
        draw_card(f, left[2], "Preços simulados", &sim_rows);
        draw_card(f, right[2], "Estatísticas", &stats_rows);
    }
}

fn draw_reports_fluxo(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw_reports_monthly(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw_reports_categories(
    f: &mut Frame,
    app: &mut App,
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

fn draw_reports_indicadores(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw_reports_sats(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw_reports_evolution(f: &mut Frame, app: &mut App, area: Rect) {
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

fn draw_tx_form(f: &mut Frame, app: &App, fm: &TxForm) {
    let active = fm.active();
    let height = active.len() as u16 + 6;
    let area = centered_rect(f.area(), 68, height);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar transação"
    } else {
        "Nova transação"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let focused = fm.focused();
    let mut lines: Vec<Line> = Vec::new();
    for field in active {
        let is_f = field == focused;
        let label = label_span(field.label(), is_f);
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
            Style::default().fg(RED),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "Tab/↑↓ campo · ←→ opção · Ctrl+U limpar · Enter salvar · Esc cancelar",
        Style::default().fg(DIM),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_acc_form(f: &mut Frame, fm: &AccForm) {
    let area = centered_rect(f.area(), 58, 9);
    f.render_widget(Clear, area);
    let block = panel_block("Nova conta");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![
        Line::from(vec![
            label_span("Nome", fm.focus == 0),
            input_span(&fm.name, fm.focus == 0, true),
        ]),
        Line::from(vec![
            label_span("Tipo", fm.focus == 1),
            input_span(
                &format!("‹ {} ›", if fm.kind_btc { "Bitcoin (btc)" } else { "Fiat" }),
                fm.focus == 1,
                false,
            ),
        ]),
        Line::from(vec![
            label_span("Moeda", fm.focus == 2),
            if fm.kind_btc {
                input_span("(BTC)", false, false)
            } else {
                input_span(&fm.currency, fm.focus == 2, true)
            },
        ]),
    ];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_fixed_form(f: &mut Frame, app: &App, fm: &FixedForm) {
    let area = centered_rect(f.area(), 64, 12);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar despesa fixa"
    } else {
        "Nova despesa fixa"
    };
    let block = panel_block(title);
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
        lines.push(Line::from(vec![label_span(lab, is_f), value]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_asset_form(f: &mut Frame, _app: &App, fm: &AssetForm) {
    let area = centered_rect(f.area(), 64, 12);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar ativo"
    } else {
        "Novo ativo"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let labels = [
        "Nome",
        "Tipo",
        "Quantidade",
        "Preço",
        "Moeda",
        "Div./ação/dia",
    ];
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
            4 => input_span(&fm.currency, is_f, true),
            _ => input_span(
                if fm.dividend.is_empty() { "0" } else { &fm.dividend },
                is_f,
                true,
            ),
        };
        lines.push(Line::from(vec![label_span(lab, is_f), value]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_profile_form(f: &mut Frame, fm: &ProfileForm) {
    let area = centered_rect(f.area(), 52, 7);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Renomear perfil"
    } else {
        "Novo perfil de preço médio"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![Line::from(vec![
        label_span("Nome", true),
        input_span(&fm.name, true, true),
    ])];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_line_form(f: &mut Frame, fm: &LineForm) {
    let area = centered_rect(f.area(), 66, 11);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar linha do perfil"
    } else {
        "Nova linha do perfil"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let labels = ["Data", "Tipo", "Sats", "Valor (R$)", "Comentário"];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.date, is_f, true),
            1 => input_span(
                &format!("‹ {} ›", line_kind_label(LINE_KIND_IDS[fm.kind_idx.min(2)])),
                is_f,
                false,
            ),
            2 => input_span(&fm.quantity, is_f, true),
            3 => input_span(&fm.amount, is_f, true),
            _ => input_span(&fm.comment, is_f, true),
        };
        lines.push(Line::from(vec![label_span(lab, is_f), value]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}
