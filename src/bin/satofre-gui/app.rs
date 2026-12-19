//! Estado da GUI, carregamento de dados, jobs em segundo plano (mercado, MCP,
//! detecção de alterações externas) e layout principal.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use chrono::{Local, NaiveDate};
use egui::{Align, Color32, Layout, RichText, Ui};
use rusqlite::Connection;
use satofre::{db, market, report, service};

use crate::dialogs::Dialog;
use crate::theme::*;
use crate::pages;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Transactions,
    Fixed,
    Assets,
    Profiles,
    Reports,
    Settings,
}

impl Page {
    pub const ALL: [Page; 7] = [
        Page::Home,
        Page::Transactions,
        Page::Fixed,
        Page::Assets,
        Page::Profiles,
        Page::Reports,
        Page::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Page::Home => "Início",
            Page::Transactions => "Transações",
            Page::Fixed => "Despesas fixas",
            Page::Assets => "Ativos",
            Page::Profiles => "Preço médio",
            Page::Reports => "Relatórios",
            Page::Settings => "Configurações",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Page::Home => "⌂",
            Page::Transactions => "⇄",
            Page::Fixed => "↻",
            Page::Assets => "◈",
            Page::Profiles => "≋",
            Page::Reports => "◔",
            Page::Settings => "⚙",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReportTab {
    Summary,
    Wealth,
    Flow,
    Sats,
    Categories,
    Indicators,
}

impl ReportTab {
    pub const ALL: [ReportTab; 6] = [
        ReportTab::Summary,
        ReportTab::Wealth,
        ReportTab::Flow,
        ReportTab::Sats,
        ReportTab::Categories,
        ReportTab::Indicators,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ReportTab::Summary => "Resumo",
            ReportTab::Wealth => "Patrimônio",
            ReportTab::Flow => "Fluxo",
            ReportTab::Sats => "Sats",
            ReportTab::Categories => "Categorias",
            ReportTab::Indicators => "Indicadores",
        }
    }
}

/// Tudo que as telas leem do banco; recarregado quando algo muda.
pub struct Data {
    pub accounts: Vec<db::AccountBalance>,
    pub accounts_lite: Vec<db::AccountLite>,
    pub categories: Vec<String>,
    pub txs: Vec<db::TxRow>,
    pub assets: Vec<db::AssetRow>,
    pub fixed: Vec<db::FixedRow>,
    pub profiles: Vec<db::Profile>,
    pub totals: report::Totals,
    pub prices: Vec<(NaiveDate, f64)>,
    pub indicators: Vec<report::IndicatorInfo>,
    pub last_update: Option<market::CacheRow>,
    pub btc_usd: Option<f64>,
    pub fx_usd: Option<f64>,
    pub live_source: String,
}

impl Data {
    fn load(conn: &Connection) -> anyhow::Result<Self> {
        Ok(Self {
            accounts: db::balances(conn)?,
            accounts_lite: db::accounts_lite(conn)?,
            categories: db::category_names(conn)?,
            txs: db::transactions(conn)?,
            assets: db::assets(conn)?,
            fixed: db::fixed_expenses(conn)?,
            profiles: db::profiles(conn)?,
            totals: report::totals_now(conn),
            prices: report::price_series(conn),
            indicators: report::indicators(conn),
            last_update: market::get(conn, "last_update"),
            btc_usd: market::get(conn, "btc_usd").map(|r| r.value),
            fx_usd: report::fx_rate(conn, "USD"),
            live_source: market::get(conn, "btc_brl").map(|r| r.source).unwrap_or_default(),
        })
    }
    pub fn price(&self) -> Option<f64> {
        self.totals.price
    }
}

/// Relatórios de um mês (cacheados por geração dos dados + mês).
pub struct MonthData {
    pub report: Option<report::MonthReport>,
    pub burn: Option<report::BurnRate>,
    pub fvv: Option<report::FixedVsVariable>,
    pub totals: Vec<report::MonthTotal>,
    pub sats: Vec<report::SatsMonth>,
    pub series: Vec<report::MonthRow>,
    pub stats: Option<report::Statistics>,
    pub ath: Option<report::AthInfo>,
    pub fixed_paid: HashMap<i64, i64>,
}

impl MonthData {
    fn load(conn: &Connection, month: &str) -> Self {
        Self {
            report: report::month_report(conn, month).ok(),
            burn: report::burn_rate(conn, month).ok(),
            fvv: report::fixed_vs_variable(conn, month).ok(),
            totals: report::monthly_totals(conn, month, 12).unwrap_or_default(),
            sats: report::sats_metrics(conn, month, 12).unwrap_or_default(),
            series: report::monthly_series(conn, month, 60).unwrap_or_default(),
            stats: report::statistics(conn).ok(),
            ath: report::ath_and_max(conn).ok(),
            fixed_paid: db::fixed_paid_map(conn, month).unwrap_or_default(),
        }
    }
}

#[derive(Default)]
pub struct TxFilter {
    pub search: String,
    pub account: Option<i64>,
    pub category: Option<String>,
    /// 0 todas · 1 despesas · 2 receitas · 3 transferências
    pub kind: u8,
    pub month: Option<String>,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

/// Captura de tela automática (teste/documentação): SATOFRE_GUI_SHOT=arquivo.png
pub struct Shot {
    pub path: String,
    pub frames: u32,
    pub requested: bool,
    pub done: Arc<AtomicBool>,
}

pub struct SatofreApp {
    pub db_path: String,
    pub password: Option<String>,
    pub conn: Option<Connection>,
    pub unlock_pw: String,
    pub unlock_err: Option<String>,

    pub page: Page,
    pub report_tab: ReportTab,
    pub month: String,
    pub hide: bool,
    pub data: Option<Data>,
    pub data_gen: u64,
    month_cache: Option<(u64, String, MonthData)>,
    stamp: Option<(SystemTime, u64)>,
    last_stamp_check: Instant,

    pub dialog: Dialog,
    pub toast: Option<Toast>,

    pub tx_filter: TxFilter,
    pub profile_open: Option<i64>,
    pub profile_year: Option<i32>,
    pub wealth_months: usize,
    pub chart_days: usize,
    pub ind_sel: usize,

    market_rx: Option<mpsc::Receiver<Result<String, String>>>,
    market_last_try: Option<Instant>,
    pub offline: bool,

    pub mcp: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    pub mcp_port: u16,

    pub shot: Option<Shot>,
}

impl SatofreApp {
    pub fn new(cc: &eframe::CreationContext<'_>, db_path: String, password: Option<String>, offline: bool) -> Self {
        apply(&cc.egui_ctx);
        let mut app = Self {
            db_path,
            password,
            conn: None,
            unlock_pw: String::new(),
            unlock_err: None,
            page: Page::Home,
            report_tab: ReportTab::Summary,
            month: Local::now().format("%Y-%m").to_string(),
            hide: false,
            data: None,
            data_gen: 0,
            month_cache: None,
            stamp: None,
            last_stamp_check: Instant::now(),
            dialog: Dialog::None,
            toast: None,
            tx_filter: TxFilter::default(),
            profile_open: None,
            profile_year: None,
            wealth_months: 24,
            chart_days: 365,
            ind_sel: 0,
            market_rx: None,
            market_last_try: None,
            offline,
            mcp: None,
            mcp_port: 5200,
            shot: std::env::var("SATOFRE_GUI_SHOT").ok().map(|path| Shot {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
        };
        if let Ok(p) = std::env::var("SATOFRE_GUI_PAGE") {
            app.goto_spec(&p);
        }
        if !db::is_encrypted_file(&app.db_path) || app.password.is_some() {
            let pw = app.password.clone();
            app.try_open(pw);
        }
        app
    }

    /// "reports:indicators", "transactions", ... (usado nas capturas de tela)
    fn goto_spec(&mut self, spec: &str) {
        let mut it = spec.split(':');
        let page = it.next().unwrap_or("");
        self.page = match page {
            "transactions" => Page::Transactions,
            "fixed" => Page::Fixed,
            "assets" => Page::Assets,
            "profiles" => Page::Profiles,
            "reports" => Page::Reports,
            "settings" => Page::Settings,
            _ => Page::Home,
        };
        if let Some(t) = it.next() {
            self.report_tab = match t {
                "wealth" => ReportTab::Wealth,
                "flow" => ReportTab::Flow,
                "sats" => ReportTab::Sats,
                "categories" => ReportTab::Categories,
                "indicators" => ReportTab::Indicators,
                _ => ReportTab::Summary,
            };
        }
    }

    fn try_open(&mut self, pw: Option<String>) {
        match db::open(&self.db_path, pw.as_deref()) {
            Ok(c) => {
                let _ = report::update_snapshots(&c);
                let div_msg = service::credit_dividends_today(&c);
                self.conn = Some(c);
                self.password = pw;
                self.unlock_err = None;
                self.unlock_pw.clear();
                self.offline = self.offline || setting(self.conn.as_ref().unwrap(), "offline") == Some("1".into());
                self.reload();
                if let Some(m) = div_msg {
                    self.notify(m);
                }
                if let Ok(s) = std::env::var("SATOFRE_GUI_DIALOG") {
                    self.dialog = crate::dialogs::open_spec(self, &s);
                }
            }
            Err(e) => {
                let msg = e.to_string();
                self.unlock_err = Some(if msg.contains("senha incorreta") {
                    "Senha incorreta. Tente novamente.".into()
                } else {
                    msg
                });
            }
        }
    }

    pub fn reload(&mut self) {
        let Some(conn) = &self.conn else { return };
        match Data::load(conn) {
            Ok(d) => {
                self.data = Some(d);
                self.data_gen += 1;
                self.stamp = service::file_stamp(&self.db_path);
            }
            Err(e) => self.notify_err(format!("erro ao carregar dados: {e}")),
        }
    }

    /// Garante o cache dos relatórios do mês selecionado.
    pub fn ensure_month(&mut self) {
        let Some(conn) = self.conn.as_ref() else { return };
        let fresh = matches!(&self.month_cache, Some((g, m, _)) if *g == self.data_gen && *m == self.month);
        if !fresh {
            self.month_cache = Some((self.data_gen, self.month.clone(), MonthData::load(conn, &self.month)));
        }
    }

    pub fn month_ref(&self) -> Option<&MonthData> {
        self.month_cache.as_ref().map(|c| &c.2)
    }

    pub fn month_data(&mut self) -> Option<&MonthData> {
        self.ensure_month();
        self.month_ref()
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), error: false, at: Instant::now() });
    }
    pub fn notify_err(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), error: true, at: Instant::now() });
    }

    /// Executa uma alteração no banco, recarrega e mostra o resultado.
    pub fn run(&mut self, f: impl FnOnce(&Connection) -> anyhow::Result<String>) -> bool {
        let Some(conn) = &self.conn else { return false };
        let r = f(conn);
        match r {
            Ok(msg) => {
                let _ = report::save_today_snapshot(conn);
                self.reload();
                if !msg.is_empty() {
                    self.notify(msg);
                }
                true
            }
            Err(e) => {
                self.notify_err(e.to_string());
                false
            }
        }
    }

    // ------------------------------------------------------- mercado

    pub fn market_busy(&self) -> bool {
        self.market_rx.is_some()
    }

    pub fn start_market_update(&mut self, manual: bool) {
        if self.market_rx.is_some() || self.conn.is_none() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let path = self.db_path.clone();
        let pw = self.password.clone();
        std::thread::spawn(move || {
            let r = db::open(&path, pw.as_deref())
                .and_then(|c| {
                    let m = market::update(&c);
                    // preço novo (ou dia novo): credita os dividendos pendentes
                    match (m, service::credit_dividends_today(&c)) {
                        (Ok(m), Some(d)) => Ok(format!("{m} · {d}")),
                        (m, _) => m,
                    }
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(r);
        });
        self.market_rx = Some(rx);
        self.market_last_try = Some(Instant::now());
        if manual {
            self.notify("buscando preço e indicadores…");
        }
    }

    fn poll_market(&mut self) {
        if let Some(rx) = &self.market_rx {
            match rx.try_recv() {
                Ok(r) => {
                    self.market_rx = None;
                    match r {
                        Ok(m) => self.notify(format!("mercado atualizado · {m}")),
                        Err(e) => self.notify_err(format!("mercado: {e}")),
                    }
                    self.reload();
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.market_rx = None,
            }
            return;
        }
        if self.offline || self.conn.is_none() {
            return;
        }
        let interval = Duration::from_secs(market::AUTO_INTERVAL_SECS);
        let waited = self.market_last_try.is_none_or(|t| t.elapsed() >= interval);
        if waited {
            if market::due(self.conn.as_ref().unwrap()) {
                self.start_market_update(false);
            } else {
                self.market_last_try = Some(Instant::now());
            }
        }
    }

    pub fn set_offline(&mut self, v: bool) {
        self.offline = v;
        if let Some(c) = &self.conn {
            set_setting(c, "offline", if v { "1" } else { "0" });
        }
    }

    // ----------------------------------------------------------- MCP

    /// Liga o MCP (se preciso) e abre um terminal com o Claude Code conectado a ele.
    pub fn open_agent(&mut self) {
        if self.mcp.is_none() {
            self.toggle_mcp();
            if self.mcp.is_none() {
                return;
            }
        }
        match satofre::agent::launch(self.mcp_port) {
            Ok(()) => self.notify("Agente aberto em outro terminal"),
            Err(e) => self.notify_err(format!("Agente: {e}")),
        }
    }

    pub fn toggle_mcp(&mut self) {
        if let Some((stop, h)) = self.mcp.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = h.join();
            self.notify("MCP desligado");
            return;
        }
        match satofre::mcp::bind(self.mcp_port) {
            Ok(server) => {
                let stop = Arc::new(AtomicBool::new(false));
                let h = satofre::mcp::spawn(server, self.db_path.clone(), self.password.clone(), stop.clone());
                self.mcp = Some((stop, h));
                self.notify(format!("MCP ligado em http://127.0.0.1:{}/mcp", self.mcp_port));
            }
            Err(e) => self.notify_err(format!("MCP: {e}")),
        }
    }

    fn check_external_changes(&mut self) {
        if self.last_stamp_check.elapsed() < Duration::from_millis(700) {
            return;
        }
        self.last_stamp_check = Instant::now();
        let cur = service::file_stamp(&self.db_path);
        if cur.is_some() && cur != self.stamp {
            self.reload();
        }
    }

    // --------------------------------------------------------- layout

    fn ui_unlock(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
            ui.add_space((ui.available_height() * 0.22).max(20.0));
            ui.vertical_centered(|ui| {
                crate::widgets::logo(ui, 64.0);
                ui.add_space(6.0);
                ui.label(RichText::new("satofre").size(34.0).strong());
                ui.label(RichText::new("finanças pessoais em sats").color(MUTED));
                ui.add_space(28.0);
                card().show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.label(RichText::new("Banco criptografado").strong());
                    ui.label(RichText::new(&self.db_path).small().color(DIM));
                    ui.add_space(8.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.unlock_pw)
                            .password(true)
                            .hint_text("senha do banco")
                            .desired_width(f32::INFINITY),
                    );
                    r.request_focus();
                    if let Some(e) = &self.unlock_err {
                        ui.label(RichText::new(format!("✕ {e}")).color(RED));
                    }
                    ui.add_space(6.0);
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let go = ui.add_sized([ui.available_width(), 34.0], primary("Abrir")).clicked();
                    if (go || enter) && !self.unlock_pw.is_empty() {
                        let pw = self.unlock_pw.clone();
                        self.try_open(Some(pw));
                    }
                });
            });
        });
    }

    fn ui_sidebar(&mut self, ui: &mut Ui) {
        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(212.0)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(12, 14)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    crate::widgets::logo(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        ui.label(RichText::new("satofre").size(19.0).strong());
                        ui.label(RichText::new("finanças em sats").small().color(MUTED));
                    });
                });
                ui.add_space(18.0);
                for p in Page::ALL {
                    if p == Page::Settings {
                        continue;
                    }
                    self.nav_button(ui, p);
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).small().color(DIM));
                    if ui
                        .add_sized([ui.available_width(), 30.0], crate::theme::primary("✦  Pedir ao agente"))
                        .on_hover_text("Abre um terminal com o Claude conectado ao satofre para lançar gastos conversando")
                        .clicked()
                    {
                        self.open_agent();
                    }
                    ui.add_space(4.0);
                    if self.mcp_card(ui) {
                        self.toggle_mcp();
                    }
                    ui.add_space(6.0);
                    self.nav_button(ui, Page::Settings);
                    ui.separator();
                });
            });
    }

    /// Cartão de status do MCP na barra lateral: bolinha, nome, porta e ação. Devolve true se clicado.
    fn mcp_card(&self, ui: &mut Ui) -> bool {
        let on = self.mcp.is_some();
        let (dot, status, action, border) = if on {
            (GREEN, format!("ligado · :{}", self.mcp_port), "Desligar", GREEN.gamma_multiply(0.45))
        } else {
            (DIM, "desligado".to_string(), "Ligar", BORDER)
        };
        let width = ui.available_width();
        let resp = egui::Frame::new()
            .fill(PANEL_HI)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(width - 20.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.5, dot);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new("Servidor MCP").size(13.0).color(TEXT));
                        ui.label(RichText::new(status).small().color(if on { GREEN } else { MUTED }));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(action).small().color(if on { MUTED } else { ACCENT }));
                    });
                });
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if on {
                format!("IA local conectando em http://127.0.0.1:{}/mcp — clique para desligar", self.mcp_port)
            } else {
                "Liga o servidor MCP local para o Claude Desktop ler e lançar seus dados".to_string()
            });
        if resp.hovered() {
            ui.painter().rect_stroke(resp.rect, 8, egui::Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
        }
        resp.clicked()
    }

    fn nav_button(&mut self, ui: &mut Ui, p: Page) {
        let sel = self.page == p;
        let text = RichText::new(format!("{}   {}", p.icon(), p.label()))
            .size(15.0)
            .color(if sel { TEXT } else { MUTED });
        let btn = egui::Button::new(text)
            .fill(if sel { ACCENT_DIM } else { Color32::TRANSPARENT })
            .stroke(if sel { egui::Stroke::new(1.0, ACCENT) } else { egui::Stroke::NONE })
            .min_size(egui::vec2(ui.available_width(), 36.0));
        if ui.add(btn).clicked() {
            self.page = p;
            if p == Page::Profiles {
                self.profile_open = None;
            }
        }
    }

    fn ui_topbar(&mut self, ui: &mut Ui) {
        egui::Panel::top("topbar")
            .exact_size(52.0)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(20, 10)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(self.page.label()).size(22.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let eye = if self.hide { "◌ mostrar valores" } else { "◉ ocultar valores" };
                        if ui.button(eye).on_hover_text("modo privacidade (esconde saldos)").clicked() {
                            self.hide = !self.hide;
                        }
                        let busy = self.market_busy();
                        let r = ui.add_enabled(!busy && !self.offline, egui::Button::new(if busy { "⟳ atualizando…" } else { "⟳ atualizar" }));
                        if r.on_hover_text("busca preço do BTC e indicadores agora").clicked() {
                            self.start_market_update(true);
                        }
                        ui.add_space(10.0);
                        if let Some(d) = &self.data {
                            crate::widgets::quote_strip(ui, d);
                        }
                    });
                });
            });
    }

    fn ui_toast(&mut self, ui: &mut Ui) {
        let Some(t) = &self.toast else { return };
        let ttl = if t.error { 8.0 } else { 4.5 };
        if t.at.elapsed().as_secs_f32() > ttl {
            self.toast = None;
            return;
        }
        let (text, error) = (t.text.clone(), t.error);
        let ctx = ui.ctx().clone();
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -22.0))
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(if error { Color32::from_rgb(70, 22, 22) } else { PANEL_HI })
                    .stroke(egui::Stroke::new(1.0, if error { RED } else { ACCENT }))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format!("{}  {}", if error { "✕" } else { "✓" }, text)).color(TEXT));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn handle_shot(&mut self, ui: &mut Ui) {
        let Some(shot) = &mut self.shot else { return };
        if shot.done.load(Ordering::Relaxed) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        shot.frames += 1;
        ui.ctx().request_repaint();
        if shot.frames == 40 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let done = shot.done.clone();
            ui.ctx().request_screenshot(move |img| {
                let _ = crate::save_png(&path, &img);
                done.store(true, Ordering::Relaxed);
            });
        }
    }
}

impl eframe::App for SatofreApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.handle_shot(ui);
        if self.conn.is_none() {
            self.ui_unlock(ui);
            return;
        }
        self.poll_market();
        self.check_external_changes();
        ui.ctx().request_repaint_after(Duration::from_millis(800));

        self.ui_sidebar(ui);
        self.ui_topbar(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 20, right: 20, top: 4, bottom: 16 }))
            .show(ui, |ui| match self.page {
                Page::Home => pages::home::ui(self, ui),
                Page::Transactions => pages::transactions::ui(self, ui),
                Page::Fixed => pages::fixed::ui(self, ui),
                Page::Assets => pages::assets::ui(self, ui),
                Page::Profiles => pages::profiles::ui(self, ui),
                Page::Reports => pages::reports::ui(self, ui),
                Page::Settings => pages::settings::ui(self, ui),
            });
        crate::dialogs::show(self, ui);
        self.ui_toast(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some((stop, h)) = self.mcp.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = h.join();
        }
    }
}

// ------------------------------------------------------------ preferências

fn setting(conn: &Connection, key: &str) -> Option<String> {
    let _ = conn.execute_batch("CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)");
    conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).ok()
}

fn set_setting(conn: &Connection, key: &str, value: &str) {
    let _ = conn.execute_batch("CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)");
    let _ = conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [key, value],
    );
}
