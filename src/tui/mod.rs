use anyhow::Result;
use chrono::{Local, Months};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::Terminal;
use rusqlite::Connection;

use crate::db;
use crate::report;

mod actions;
mod format;
mod input;
mod key;
mod theme;
mod ui;

use input::handle_mouse;
use key::handle_key;
use ui::draw;
pub(crate) use format::*;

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

struct BackupForm {
    file: String,
    password: String,
    confirm: String,
    focus: usize,
    error: Option<String>,
}

struct RestoreForm {
    file: String,
    password: String,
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
    BackupForm(Box<BackupForm>),
    RestoreForm(Box<RestoreForm>),
    ConfirmRestore {
        file: String,
        password: String,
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
    profile_year: i32,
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
    /// job de dados de mercado (Coinbase/Binance/bitcoin.com/...) em segundo plano
    market_rx: Option<mpsc::Receiver<Result<String, String>>>,
    market_last_try: Option<Instant>,
    offline: bool,
    /// Relatórios › Indicadores: linha selecionada e período do gráfico (dias; 0 = tudo)
    ind_sel: usize,
    chart_days: usize,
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
            profile_year: Local::now().format("%Y").to_string().parse().unwrap_or(2026),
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
            market_rx: None,
            market_last_try: None,
            offline: false,
            ind_sel: 0,
            chart_days: 365,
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
                    self.lines_in_profile_year().len()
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

    fn lines_in_profile_year(&self) -> Vec<db::ProfileLine> {
        let prefix = format!("{}-", self.profile_year);
        self.prof_lines
            .iter()
            .filter(|l| l.date.starts_with(&prefix))
            .cloned()
            .collect()
    }

    fn set_profile_open(&mut self, p: &db::Profile) -> Result<()> {
        self.profile_open = Some(p.id);
        self.prof_lines = db::profile_lines(self.conn, p.id)?;
        let latest_year = self
            .prof_lines
            .iter()
            .filter_map(|l| l.date.get(0..4))
            .filter_map(|y| y.parse::<i32>().ok())
            .max();
        self.profile_year = latest_year.unwrap_or_else(|| {
            Local::now()
                .format("%Y")
                .to_string()
                .parse()
                .unwrap_or(2026)
        });
        self.sel = 0;
        self.offset = 0;
        Ok(())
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

fn toggle_mcp(app: &mut App) {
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

/// Dispara a atualização de mercado numa thread (conexão própria ao banco).
fn start_market_update(app: &mut App, manual: bool) {
    if app.market_rx.is_some() {
        if manual {
            app.message = Some("atualização de mercado já em andamento…".into());
        }
        return;
    }
    if app.db_path.is_empty() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let path = app.db_path.clone();
    let pw = app.db_password.clone();
    std::thread::spawn(move || {
        let r = db::open(&path, pw.as_deref())
            .and_then(|c| crate::market::update(&c))
            .map_err(|e| e.to_string());
        let _ = tx.send(r);
    });
    app.market_rx = Some(rx);
    app.market_last_try = Some(Instant::now());
    if manual {
        app.message = Some("buscando preço e indicadores…".into());
    }
}

fn poll_market(app: &mut App) {
    if let Some(rx) = &app.market_rx {
        match rx.try_recv() {
            Ok(r) => {
                app.market_rx = None;
                app.message = Some(match r {
                    Ok(m) => format!("mercado atualizado: {m}"),
                    Err(e) => format!("mercado: {}", trunc(&e, 120)),
                });
                if let Ok(()) = app.reload() {
                    app.db_stamp = file_stamp(&app.db_path);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => app.market_rx = None,
        }
        return;
    }
    if app.offline {
        return;
    }
    let interval = Duration::from_secs(crate::market::AUTO_INTERVAL_SECS);
    let waited = app.market_last_try.map_or(true, |t| t.elapsed() >= interval);
    if waited && crate::market::due(app.conn) {
        start_market_update(app, false);
    } else if waited {
        app.market_last_try = Some(Instant::now());
    }
}

pub fn run(conn: &mut Connection, db_path: &str, db_password: Option<String>, offline: bool) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture, SetTitle("satofre"))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(conn)?;
    app.db_path = db_path.to_string();
    app.db_password = db_password;
    app.db_stamp = file_stamp(db_path);
    app.offline = offline;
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

        poll_market(app);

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

