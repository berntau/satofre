//! Janelas modais: formulários de cadastro/edição, confirmações, backup e restauração.

use egui::{RichText, Ui};
use satofre::service::{self, AssetInput, FixedInput, LineInput, TxInput, TxKind};
use satofre::{backup, db};

use crate::app::SatofreApp;
use crate::fmt;
use crate::theme::*;

pub enum Pending {
    DeleteTx(i64),
    DeleteFixed(i64),
    UndoFixed(i64),
    DeleteAsset(i64),
    DeleteProfile(i64),
    DeleteLine(i64),
    Restore { file: String, password: String },
}

pub enum Dialog {
    None,
    Tx { input: TxInput, date: String, err: Option<String> },
    Account { name: String, btc: bool, currency: String, err: Option<String> },
    Fixed { input: FixedInput, err: Option<String> },
    Asset { input: AssetInput, err: Option<String> },
    Profile { id: Option<i64>, name: String, err: Option<String> },
    Line { input: LineInput, date: String, err: Option<String> },
    Confirm { title: String, text: String, action: Pending },
    Backup { file: String, password: String, confirm: String, err: Option<String> },
    Restore { file: String, password: String, err: Option<String> },
}

fn today_br() -> String {
    chrono::Local::now().format("%d/%m/%Y").to_string()
}

// --------------------------------------------------------------- aberturas

pub fn new_tx(app: &SatofreApp, kind: TxKind) -> Dialog {
    let accs = app.data.as_ref().map(|d| d.accounts_lite.clone()).unwrap_or_default();
    let first_fiat = accs.iter().find(|a| a.kind != "btc").or(accs.first()).map(|a| a.id).unwrap_or(0);
    let first_btc = accs.iter().find(|a| a.kind == "btc").or(accs.first()).map(|a| a.id).unwrap_or(0);
    Dialog::Tx {
        input: TxInput {
            editing_id: None,
            fixed_link: None,
            kind,
            date: String::new(),
            description: String::new(),
            amount: String::new(),
            account_id: first_fiat,
            to_account_id: if kind == TxKind::Transfer { first_btc } else { first_fiat },
            to_amount: String::new(),
            category: String::new(),
            excluded: kind == TxKind::Transfer,
        },
        date: today_br(),
        err: None,
    }
}

pub fn edit_tx(app: &SatofreApp, tx: &db::TxRow) -> Dialog {
    let Some(conn) = &app.conn else { return Dialog::None };
    match service::tx_input_from(conn, tx) {
        Ok(input) => {
            let date = fmt::date_br(&input.date);
            Dialog::Tx { input, date, err: None }
        }
        Err(_) => Dialog::None,
    }
}

pub fn pay_fixed(f: &db::FixedRow, month: &str) -> Dialog {
    Dialog::Tx {
        input: TxInput {
            editing_id: None,
            fixed_link: Some((f.id, month.to_string())),
            kind: TxKind::Expense,
            date: String::new(),
            description: f.name.clone(),
            amount: service::fmt_input(f.amount, &f.account_kind).replace('.', ","),
            account_id: f.account_id,
            to_account_id: f.account_id,
            to_amount: String::new(),
            category: f.category_name.clone(),
            excluded: false,
        },
        date: fmt::date_br(&format!("{}-{:02}", month, f.day.clamp(1, 28))),
        err: None,
    }
}

pub fn new_fixed(app: &SatofreApp) -> Dialog {
    let acc = app
        .data
        .as_ref()
        .and_then(|d| d.accounts_lite.iter().find(|a| a.kind != "btc").or(d.accounts_lite.first()).map(|a| a.id))
        .unwrap_or(0);
    Dialog::Fixed {
        input: FixedInput {
            editing_id: None,
            name: String::new(),
            amount: String::new(),
            day: "5".into(),
            account_id: acc,
            category: String::new(),
            enabled: true,
        },
        err: None,
    }
}

pub fn edit_fixed(f: &db::FixedRow) -> Dialog {
    Dialog::Fixed {
        input: FixedInput {
            editing_id: Some(f.id),
            name: f.name.clone(),
            amount: service::fmt_input(f.amount, &f.account_kind).replace('.', ","),
            day: f.day.to_string(),
            account_id: f.account_id,
            category: f.category_name.clone(),
            enabled: f.enabled,
        },
        err: None,
    }
}

pub fn new_asset() -> Dialog {
    Dialog::Asset {
        input: AssetInput {
            editing_id: None,
            name: String::new(),
            kind: "Ação".into(),
            quantity: String::new(),
            price: String::new(),
            currency: "USD".into(),
            dividend: String::new(),
            dividend_account: None,
        },
        err: None,
    }
}

pub fn edit_asset(a: &db::AssetRow) -> Dialog {
    Dialog::Asset {
        input: AssetInput {
            editing_id: Some(a.id),
            name: a.name.clone(),
            kind: a.kind.clone(),
            quantity: fmt::dec(a.quantity, 8).trim_end_matches('0').trim_end_matches(',').to_string(),
            price: fmt::dec(a.price, 2),
            currency: a.currency.clone(),
            dividend: if a.dividend_per_share > 0.0 { fmt::dec(a.dividend_per_share, 4) } else { String::new() },
            dividend_account: a.dividend_account_id,
        },
        err: None,
    }
}

pub fn new_line(profile_id: i64) -> Dialog {
    Dialog::Line {
        input: LineInput {
            editing_id: None,
            profile_id,
            kind: "buy".into(),
            date: String::new(),
            quantity: String::new(),
            amount: String::new(),
            comment: String::new(),
        },
        date: today_br(),
        err: None,
    }
}

pub fn edit_line(l: &db::ProfileLine) -> Dialog {
    Dialog::Line {
        input: LineInput {
            editing_id: Some(l.id),
            profile_id: l.profile_id,
            kind: l.kind.clone(),
            date: l.date.clone(),
            quantity: l.quantity.to_string(),
            amount: fmt::dec(l.amount as f64 / 100.0, 2),
            comment: l.comment.clone(),
        },
        date: fmt::date_br(&l.date),
        err: None,
    }
}

pub fn confirm(title: &str, text: String, action: Pending) -> Dialog {
    Dialog::Confirm { title: title.into(), text, action }
}

pub fn backup_dialog(app: &SatofreApp) -> Dialog {
    Dialog::Backup {
        file: service::default_backup_file(&app.db_path),
        password: String::new(),
        confirm: String::new(),
        err: None,
    }
}

/// Usado nas capturas de tela automáticas (SATOFRE_GUI_DIALOG).
pub fn open_spec(app: &SatofreApp, s: &str) -> Dialog {
    match s {
        "tx" => new_tx(app, TxKind::Expense),
        "transfer" => new_tx(app, TxKind::Transfer),
        "fixed" => new_fixed(app),
        "asset" => new_asset(),
        "account" => Dialog::Account { name: String::new(), btc: false, currency: "BRL".into(), err: None },
        "backup" => backup_dialog(app),
        _ => Dialog::None,
    }
}

// ---------------------------------------------------------------- campos

fn field_label(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).color(MUTED));
}

fn text(ui: &mut Ui, v: &mut String, hint: &str) -> egui::Response {
    ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(f32::INFINITY))
}

fn account_combo(ui: &mut Ui, id: &str, accounts: &[db::AccountLite], sel: &mut i64) {
    let cur = accounts
        .iter()
        .find(|a| a.id == *sel)
        .map(|a| format!("{} · {}", a.name, a.currency))
        .unwrap_or_else(|| "escolha…".into());
    egui::ComboBox::from_id_salt(id).selected_text(cur).width(ui.available_width()).show_ui(ui, |ui| {
        for a in accounts {
            ui.selectable_value(sel, a.id, format!("{} · {}", a.name, a.currency));
        }
    });
}

fn category_field(ui: &mut Ui, id: &str, cats: &[String], v: &mut String) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(v)
                .hint_text("ex.: Alimentação (nova é criada)")
                .desired_width(ui.available_width() - 44.0),
        );
        egui::ComboBox::from_id_salt(id).selected_text("").width(32.0).show_ui(ui, |ui| {
            for c in cats {
                if ui.selectable_label(v == c, c).clicked() {
                    *v = c.clone();
                }
            }
        });
    });
}

fn unit_hint(accounts: &[db::AccountLite], id: i64) -> &'static str {
    match accounts.iter().find(|a| a.id == id) {
        Some(a) if a.kind == "btc" => "em BTC, ex.: 0,00079122",
        _ => "ex.: 45,90",
    }
}

fn error(ui: &mut Ui, err: &Option<String>) {
    if let Some(e) = err {
        ui.label(RichText::new(format!("✕ {e}")).color(RED));
    }
}

/// Rodapé padrão: [Cancelar] [Salvar] — devolve (salvar, cancelar).
fn buttons(ui: &mut Ui, save_label: &str) -> (bool, bool) {
    let mut save = false;
    let mut cancel = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(primary(save_label)).clicked() {
                save = true;
            }
            if ui.button("Cancelar").clicked() {
                cancel = true;
            }
        });
    });
    if ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.ctrl) {
        save = true;
    }
    (save, cancel)
}

// ---------------------------------------------------------------- exibição

pub fn show(app: &mut SatofreApp, ui: &mut Ui) {
    if matches!(app.dialog, Dialog::None) {
        return;
    }
    let mut dlg = std::mem::replace(&mut app.dialog, Dialog::None);
    let ctx = ui.ctx().clone();
    let accounts = app.data.as_ref().map(|d| d.accounts_lite.clone()).unwrap_or_default();
    let cats = app.data.as_ref().map(|d| d.categories.clone()).unwrap_or_default();
    let mut keep = true;

    let modal = egui::Modal::new(egui::Id::unique("dialog")).frame(
        egui::Frame::new().fill(PANEL).stroke(egui::Stroke::new(1.0, BORDER)).corner_radius(14).inner_margin(22),
    );
    let resp = modal.show(&ctx, |ui| {
        ui.set_width(440.0);
        match &mut dlg {
            Dialog::None => {}
            Dialog::Tx { input, date, err } => {
                let title = if input.fixed_link.is_some() {
                    "Pagar despesa fixa".to_string()
                } else if input.editing_id.is_some() {
                    format!("Editar {}", input.kind.label().to_lowercase())
                } else {
                    format!("Nova {}", input.kind.label().to_lowercase())
                };
                ui.heading(title);
                ui.add_space(6.0);
                if input.fixed_link.is_none() {
                    ui.horizontal(|ui| {
                        for k in TxKind::ALL {
                            let sel = input.kind == k;
                            let col = match k {
                                TxKind::Expense => RED,
                                TxKind::Income => GREEN,
                                TxKind::Transfer => BLUE,
                            };
                            let b = egui::Button::new(RichText::new(k.label()).color(if sel { BG } else { MUTED }).strong())
                                .fill(if sel { col } else { PANEL_HI })
                                .corner_radius(16);
                            if ui.add(b).clicked() {
                                input.kind = k;
                                input.excluded = k == TxKind::Transfer;
                            }
                        }
                    });
                }
                egui::Grid::new("txform").num_columns(2).spacing([12.0, 10.0]).min_col_width(110.0).show(ui, |ui| {
                    field_label(ui, "Data");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(date).hint_text("DD/MM/AAAA").desired_width(130.0));
                        if ui.small_button("hoje").clicked() {
                            *date = today_br();
                        }
                        if ui.small_button("ontem").clicked() {
                            *date = (chrono::Local::now() - chrono::Duration::days(1)).format("%d/%m/%Y").to_string();
                        }
                    });
                    ui.end_row();
                    field_label(ui, "Descrição");
                    text(ui, &mut input.description, "ex.: Mercado, Salário, Compra de BTC");
                    ui.end_row();
                    field_label(ui, if input.kind == TxKind::Transfer { "Sai de" } else { "Conta" });
                    account_combo(ui, "acc", &accounts, &mut input.account_id);
                    ui.end_row();
                    field_label(ui, "Valor");
                    text(ui, &mut input.amount, unit_hint(&accounts, input.account_id));
                    ui.end_row();
                    if input.kind == TxKind::Transfer {
                        field_label(ui, "Entra em");
                        account_combo(ui, "to", &accounts, &mut input.to_account_id);
                        ui.end_row();
                        field_label(ui, "Valor recebido");
                        text(ui, &mut input.to_amount, unit_hint(&accounts, input.to_account_id));
                        ui.end_row();
                    }
                    field_label(ui, "Categoria");
                    category_field(ui, "cat", &cats, &mut input.category);
                    ui.end_row();
                    field_label(ui, "");
                    ui.checkbox(&mut input.excluded, "não contar nos relatórios (ex.: transferência)");
                    ui.end_row();
                });
                error(ui, err);
                let (save, cancel) = buttons(ui, "Salvar");
                if cancel {
                    keep = false;
                }
                if save {
                    input.date = fmt::date_iso(date);
                    let inp = input.clone();
                    let r = app.conn.as_ref().map(|c| service::save_tx(c, &inp));
                    match r {
                        Some(Ok(msg)) => {
                            app.run(|_| Ok(msg));
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Account { name, btc, currency, err } => {
                ui.heading("Nova conta");
                ui.add_space(6.0);
                egui::Grid::new("accform").num_columns(2).spacing([12.0, 10.0]).min_col_width(110.0).show(ui, |ui| {
                    field_label(ui, "Nome");
                    text(ui, name, "ex.: Banco, Carteira BTC");
                    ui.end_row();
                    field_label(ui, "Tipo");
                    ui.horizontal(|ui| {
                        ui.radio_value(btc, false, "Dinheiro (fiat)");
                        ui.radio_value(btc, true, "Bitcoin (sats)");
                    });
                    ui.end_row();
                    if !*btc {
                        field_label(ui, "Moeda");
                        ui.add(egui::TextEdit::singleline(currency).desired_width(80.0));
                        ui.end_row();
                    }
                });
                error(ui, err);
                let (save, cancel) = buttons(ui, "Criar conta");
                if cancel {
                    keep = false;
                }
                if save {
                    let (n, b, c) = (name.clone(), *btc, currency.clone());
                    match app.conn.as_ref().map(|conn| service::create_account(conn, &n, b, &c)) {
                        Some(Ok(m)) => {
                            app.run(|_| Ok(m));
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Fixed { input, err } => {
                ui.heading(if input.editing_id.is_some() { "Editar despesa fixa" } else { "Nova despesa fixa" });
                ui.label(RichText::new("Contas que se repetem todo mês: aluguel, plano, assinatura…").color(DIM));
                ui.add_space(6.0);
                egui::Grid::new("fixform").num_columns(2).spacing([12.0, 10.0]).min_col_width(110.0).show(ui, |ui| {
                    field_label(ui, "Nome");
                    text(ui, &mut input.name, "ex.: Streaming, Academia");
                    ui.end_row();
                    field_label(ui, "Valor mensal");
                    text(ui, &mut input.amount, unit_hint(&accounts, input.account_id));
                    ui.end_row();
                    field_label(ui, "Dia do mês");
                    let mut d = parse_day(&input.day);
                    if ui.add(egui::DragValue::new(&mut d).range(1..=28).suffix(" de cada mês")).changed() {
                        input.day = d.to_string();
                    }
                    ui.end_row();
                    field_label(ui, "Conta");
                    account_combo(ui, "facc", &accounts, &mut input.account_id);
                    ui.end_row();
                    field_label(ui, "Categoria");
                    category_field(ui, "fcat", &cats, &mut input.category);
                    ui.end_row();
                    field_label(ui, "");
                    ui.checkbox(&mut input.enabled, "ativa");
                    ui.end_row();
                });
                error(ui, err);
                let (save, cancel) = buttons(ui, "Salvar");
                if cancel {
                    keep = false;
                }
                if save {
                    let inp = input.clone();
                    match app.conn.as_ref().map(|c| service::save_fixed(c, &inp)) {
                        Some(Ok(m)) => {
                            app.run(|_| Ok(m));
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Asset { input, err } => {
                ui.heading(if input.editing_id.is_some() { "Editar ativo" } else { "Novo ativo" });
                ui.add_space(6.0);
                egui::Grid::new("assetform").num_columns(2).spacing([12.0, 10.0]).min_col_width(130.0).show(ui, |ui| {
                    field_label(ui, "Nome / ticker");
                    text(ui, &mut input.name, "ex.: SATA, IVVB11");
                    ui.end_row();
                    field_label(ui, "Tipo");
                    egui::ComboBox::from_id_salt("akind").selected_text(input.kind.clone()).show_ui(ui, |ui| {
                        for k in service::ASSET_KINDS {
                            ui.selectable_value(&mut input.kind, k.to_string(), k);
                        }
                    });
                    ui.end_row();
                    field_label(ui, "Quantidade");
                    text(ui, &mut input.quantity, "ex.: 2,1909");
                    ui.end_row();
                    field_label(ui, "Preço unitário");
                    text(ui, &mut input.price, "ex.: 70,42");
                    ui.end_row();
                    field_label(ui, "Moeda");
                    ui.add(egui::TextEdit::singleline(&mut input.currency).desired_width(80.0));
                    ui.end_row();
                    field_label(ui, "Dividendo / dia");
                    text(ui, &mut input.dividend, "opcional, por ação, ex.: 0,0502");
                    ui.end_row();
                    field_label(ui, "Creditar todo dia em");
                    let cur = input
                        .dividend_account
                        .and_then(|id| accounts.iter().find(|a| a.id == id))
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| "não creditar".into());
                    egui::ComboBox::from_id_salt("adivacc").selected_text(cur).width(ui.available_width()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut input.dividend_account, None, "não creditar");
                        for a in &accounts {
                            ui.selectable_value(&mut input.dividend_account, Some(a.id), a.name.as_str());
                        }
                    });
                    ui.end_row();
                });
                if input.dividend_account.is_some() {
                    ui.label(
                        RichText::new("Lança a cada dia de pregão (seg–sex, sem feriados da bolsa americana para ativos em USD) o dividendo estimado (quantidade × dividendo, no preço do BTC do dia). Edite o lançamento quando souber o valor exato.")
                            .small()
                            .color(MUTED),
                    );
                }
                error(ui, err);
                let (save, cancel) = buttons(ui, "Salvar");
                if cancel {
                    keep = false;
                }
                if save {
                    let inp = input.clone();
                    match app.conn.as_ref().map(|c| service::save_asset(c, &inp)) {
                        Some(Ok(m)) => {
                            app.run(|_| Ok(m));
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Profile { id, name, err } => {
                ui.heading(if id.is_some() { "Renomear perfil" } else { "Novo perfil de preço médio" });
                ui.add_space(6.0);
                text(ui, name, "ex.: Bitcoin, Corretora X");
                error(ui, err);
                let (save, cancel) = buttons(ui, "Salvar");
                if cancel {
                    keep = false;
                }
                if save {
                    let (i, n) = (*id, name.clone());
                    match app.conn.as_ref().map(|c| service::save_profile(c, i, &n)) {
                        Some(Ok(m)) => {
                            app.run(|_| Ok(m));
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Line { input, date, err } => {
                ui.heading(if input.editing_id.is_some() { "Editar operação" } else { "Nova operação" });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for (id, label) in service::LINE_KINDS {
                        let sel = input.kind == id;
                        let b = egui::Button::new(RichText::new(label).color(if sel { BG } else { MUTED }).strong())
                            .fill(if sel { ACCENT } else { PANEL_HI })
                            .corner_radius(16);
                        if ui.add(b).clicked() {
                            input.kind = id.to_string();
                        }
                    }
                });
                egui::Grid::new("lineform").num_columns(2).spacing([12.0, 10.0]).min_col_width(130.0).show(ui, |ui| {
                    field_label(ui, "Data");
                    ui.add(egui::TextEdit::singleline(date).hint_text("DD/MM/AAAA").desired_width(130.0));
                    ui.end_row();
                    field_label(ui, "Quantidade (sats)");
                    text(ui, &mut input.quantity, "ex.: 79122");
                    ui.end_row();
                    field_label(ui, "Valor total (R$)");
                    text(ui, &mut input.amount, "ex.: 200,00");
                    ui.end_row();
                    field_label(ui, "Comentário");
                    text(ui, &mut input.comment, "opcional");
                    ui.end_row();
                });
                if let (Ok(q), Some(v)) = (input.quantity.trim().replace('.', "").parse::<i64>(), service::parse_amount(&input.amount)) {
                    if q > 0 {
                        ui.label(RichText::new(format!("preço por BTC: {}", fmt::price_brl(v / q as f64 * 1e8))).color(DIM));
                    }
                }
                error(ui, err);
                let (save, cancel) = buttons(ui, "Salvar");
                if cancel {
                    keep = false;
                }
                if save {
                    input.date = fmt::date_iso(date);
                    let inp = input.clone();
                    match app.conn.as_ref().map(|c| service::save_line(c, &inp)) {
                        Some(Ok(m)) => {
                            app.run(|_| Ok(m));
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Confirm { title, text, action } => {
                ui.heading(title.as_str());
                ui.add_space(4.0);
                ui.label(text.as_str());
                ui.add_space(10.0);
                let mut yes = false;
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(danger("Confirmar")).clicked() {
                            yes = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            keep = false;
                        }
                    });
                });
                if yes {
                    keep = false;
                    run_pending(app, action);
                }
            }
            Dialog::Backup { file, password, confirm, err } => {
                ui.heading("Exportar backup criptografado");
                ui.label(RichText::new("Arquivo .satofre com todos os dados, protegido por senha (Argon2id + XChaCha20).").color(DIM));
                ui.add_space(6.0);
                egui::Grid::new("bkform").num_columns(2).spacing([12.0, 10.0]).min_col_width(110.0).show(ui, |ui| {
                    field_label(ui, "Arquivo");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(file).desired_width(ui.available_width() - 90.0));
                        if ui.button("Escolher…").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .set_file_name(std::path::Path::new(file.as_str()).file_name().and_then(|s| s.to_str()).unwrap_or("satofre.satofre"))
                                .add_filter("backup satofre", &["satofre"])
                                .save_file()
                            {
                                *file = p.to_string_lossy().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    field_label(ui, "Senha");
                    ui.add(egui::TextEdit::singleline(password).password(true).desired_width(f32::INFINITY));
                    ui.end_row();
                    field_label(ui, "Repita a senha");
                    ui.add(egui::TextEdit::singleline(confirm).password(true).desired_width(f32::INFINITY));
                    ui.end_row();
                });
                ui.label(RichText::new("Sem a senha o backup não pode ser aberto — guarde-a bem.").small().color(WARM));
                error(ui, err);
                let (save, cancel) = buttons(ui, "Criar backup");
                if cancel {
                    keep = false;
                }
                if save {
                    let (f, p, c) = (file.clone(), password.clone(), confirm.clone());
                    match app.conn.as_ref().map(|conn| service::make_backup(conn, &f, &p, &c)) {
                        Some(Ok(m)) => {
                            app.notify(m);
                            keep = false;
                        }
                        Some(Err(e)) => *err = Some(e.to_string()),
                        None => keep = false,
                    }
                }
            }
            Dialog::Restore { file, password, err } => {
                ui.heading("Importar backup");
                ui.label(RichText::new("Substitui TODOS os dados atuais pelos do backup.").color(WARM));
                ui.add_space(6.0);
                egui::Grid::new("rsform").num_columns(2).spacing([12.0, 10.0]).min_col_width(110.0).show(ui, |ui| {
                    field_label(ui, "Arquivo");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(file).desired_width(ui.available_width() - 90.0));
                        if ui.button("Escolher…").clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("backup satofre", &["satofre"]).pick_file() {
                                *file = p.to_string_lossy().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    field_label(ui, "Senha do backup");
                    ui.add(egui::TextEdit::singleline(password).password(true).desired_width(f32::INFINITY));
                    ui.end_row();
                });
                error(ui, err);
                let (save, cancel) = buttons(ui, "Continuar");
                if cancel {
                    keep = false;
                }
                if save {
                    if file.trim().is_empty() || password.is_empty() {
                        *err = Some("escolha o arquivo e informe a senha".into());
                    } else {
                        let has = app.conn.as_ref().map(|c| backup::has_data(c).unwrap_or(false)).unwrap_or(false);
                        let action = Pending::Restore { file: file.trim().to_string(), password: password.clone() };
                        if has {
                            app.dialog = confirm_restore(action);
                            keep = false;
                        } else {
                            keep = false;
                            run_pending(app, &action);
                        }
                    }
                }
            }
        }
    });
    if resp.should_close() {
        keep = false;
    }
    if keep && matches!(app.dialog, Dialog::None) {
        app.dialog = dlg;
    }
}

fn confirm_restore(action: Pending) -> Dialog {
    confirm(
        "Substituir todos os dados?",
        "O banco atual já tem lançamentos. Importar o backup apaga tudo e coloca os dados do arquivo no lugar. Recomendo exportar um backup do estado atual antes.".into(),
        action,
    )
}

fn parse_day(s: &str) -> i64 {
    s.trim().parse().unwrap_or(5)
}

fn run_pending(app: &mut SatofreApp, action: &Pending) {
    match action {
        Pending::DeleteTx(id) => {
            let id = *id;
            app.run(|c| service::delete_tx(c, id).map(|_| "transação excluída".into()));
        }
        Pending::DeleteFixed(id) => {
            let id = *id;
            app.run(|c| db::delete_fixed(c, id).map(|_| "despesa fixa excluída".into()));
        }
        Pending::UndoFixed(tx) => {
            let tx = *tx;
            app.run(|c| db::delete_tx(c, tx).map(|_| "pagamento desfeito — voltou a pendente".into()));
        }
        Pending::DeleteAsset(id) => {
            let id = *id;
            app.run(|c| db::delete_asset(c, id).map(|_| "ativo excluído".into()));
        }
        Pending::DeleteProfile(id) => {
            let id = *id;
            if app.run(|c| db::delete_profile(c, id).map(|_| "perfil excluído".into())) {
                app.profile_open = None;
            }
        }
        Pending::DeleteLine(id) => {
            let id = *id;
            app.run(|c| db::delete_line(c, id).map(|_| "operação excluída".into()));
        }
        Pending::Restore { file, password } => {
            let (f, p) = (file.clone(), password.clone());
            app.run(|c| backup::restore(c, &f, &p).map(|s| format!("backup restaurado ({s})")));
        }
    }
}
