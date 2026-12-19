//! Regras de negócio compartilhadas pela TUI, pela GUI e pelo MCP:
//! validação de formulários, gravação, pagamentos de fixas e cálculos de preço médio.
//! As interfaces só montam os `*Input` com o que o usuário digitou.

use anyhow::{anyhow, bail, Result};
use chrono::{Months, NaiveDate};
use rusqlite::Connection;

use crate::db;

// ------------------------------------------------------------- números

/// Valor positivo digitado ("25,90" ou "25.90").
pub fn parse_amount(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', ".");
    let v: f64 = t.parse().ok()?;
    if v > 0.0 && v.is_finite() { Some(v) } else { None }
}

/// Reais → centavos; BTC → sats.
pub fn to_units(v: f64, kind: &str) -> i64 {
    if kind == "btc" { (v * 1e8).round() as i64 } else { (v * 100.0).round() as i64 }
}

/// Unidades internas → texto editável (centavos → "25.90"; sats → "0.00012345").
pub fn fmt_input(units: i64, kind: &str) -> String {
    if kind == "btc" {
        format!("{:.8}", units as f64 / 1e8)
    } else {
        format!("{:.2}", units as f64 / 100.0)
    }
}

pub fn fmt_int(n: i64) -> String {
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

pub fn shift_month(m: &str, delta: i32) -> String {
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

fn check_date(date: &str) -> Result<String> {
    let d = date.trim();
    if NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
        bail!("data inválida — use AAAA-MM-DD");
    }
    Ok(d.to_string())
}

fn category_id(conn: &Connection, name: &str) -> Result<Option<i64>> {
    let n = name.trim();
    if n.is_empty() { Ok(None) } else { Ok(Some(db::get_or_create_category(conn, n)?)) }
}

fn account(conn: &Connection, id: i64) -> Result<db::AccountLite> {
    db::accounts_lite(conn)?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| anyhow!("conta não encontrada"))
}

// ------------------------------------------------------------ transações

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TxKind {
    Expense,
    Income,
    Transfer,
}

impl TxKind {
    pub const ALL: [TxKind; 3] = [TxKind::Expense, TxKind::Income, TxKind::Transfer];
    pub fn label(self) -> &'static str {
        match self {
            TxKind::Expense => "Despesa",
            TxKind::Income => "Receita",
            TxKind::Transfer => "Transferência",
        }
    }
    pub fn shift(self, d: i32) -> TxKind {
        let i = Self::ALL.iter().position(|x| *x == self).unwrap_or(0) as i32;
        Self::ALL[((i + d).rem_euclid(3)) as usize]
    }
}

#[derive(Clone, Debug)]
pub struct TxInput {
    pub editing_id: Option<i64>,
    /// (id da despesa fixa, mês AAAA-MM) quando é o pagamento de uma fixa
    pub fixed_link: Option<(i64, String)>,
    pub kind: TxKind,
    pub date: String,
    pub description: String,
    pub amount: String,
    pub account_id: i64,
    pub to_account_id: i64,
    pub to_amount: String,
    pub category: String,
    pub excluded: bool,
}

/// Exclui uma transação (as duas pernas, se for transferência).
pub fn delete_tx(conn: &Connection, id: i64) -> Result<()> {
    let pair = db::transactions(conn)?
        .iter()
        .find(|t| t.id == id)
        .and_then(|t| t.pair_id);
    match pair {
        Some(pid) => db::delete_pair(conn, pid),
        None => db::delete_tx(conn, id),
    }
}

pub fn save_tx(conn: &Connection, f: &TxInput) -> Result<String> {
    let date = check_date(&f.date)?;
    let description = f.description.trim().to_string();
    if description.is_empty() {
        bail!("descrição vazia");
    }
    let amount = parse_amount(&f.amount)
        .ok_or_else(|| anyhow!("valor inválido (use número positivo, ex.: 25,00)"))?;
    let acc = account(conn, f.account_id)?;
    let to = if f.kind == TxKind::Transfer {
        let to = account(conn, f.to_account_id)?;
        if to.id == acc.id {
            bail!("conta destino igual à origem");
        }
        let to_amount =
            parse_amount(&f.to_amount).ok_or_else(|| anyhow!("valor destino inválido"))?;
        Some((to, to_amount))
    } else {
        None
    };
    let cat_id = category_id(conn, &f.category)?;

    // edição: apaga o que existia (e a outra perna, se transferência)
    if let Some(id) = f.editing_id {
        delete_tx(conn, id)?;
    }

    match (f.kind, to) {
        (TxKind::Transfer, Some((to, to_amount))) => {
            let pid = db::next_pair_id(conn)?;
            for (acc_id, units) in [
                (acc.id, -to_units(amount, &acc.kind)),
                (to.id, to_units(to_amount, &to.kind)),
            ] {
                db::insert_tx(
                    conn,
                    &db::NewTx {
                        date: date.clone(),
                        description: description.clone(),
                        category_id: cat_id,
                        account_id: acc_id,
                        amount: units,
                        excluded: f.excluded,
                        pair_id: Some(pid),
                        fixed_expense_id: None,
                        fixed_ref: None,
                    },
                )?;
            }
            Ok(format!("transferência salva: {} → {}", acc.name, to.name))
        }
        _ => {
            let units = to_units(amount, &acc.kind);
            let signed = if f.kind == TxKind::Expense { -units } else { units };
            db::insert_tx(
                conn,
                &db::NewTx {
                    date,
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: acc.id,
                    amount: signed,
                    excluded: f.excluded,
                    pair_id: None,
                    fixed_expense_id: f.fixed_link.as_ref().map(|(id, _)| *id),
                    fixed_ref: f.fixed_link.as_ref().map(|(_, r)| r.clone()),
                },
            )?;
            Ok(format!("{} salva: {}", f.kind.label().to_lowercase(), description))
        }
    }
}

/// Formulário preenchido a partir de uma transação existente (para editar).
pub fn tx_input_from(conn: &Connection, tx: &db::TxRow) -> Result<TxInput> {
    let mut input = TxInput {
        editing_id: Some(tx.id),
        fixed_link: tx.fixed_expense_id.zip(tx.fixed_ref.clone()),
        kind: if tx.amount < 0 { TxKind::Expense } else { TxKind::Income },
        date: tx.date.clone(),
        description: tx.description.clone(),
        amount: fmt_input(tx.amount.abs(), &tx.kind),
        account_id: tx.account_id,
        to_account_id: tx.account_id,
        to_amount: String::new(),
        category: tx.category.clone(),
        excluded: tx.excluded,
    };
    if let Some(pid) = tx.pair_id {
        let all = db::transactions(conn)?;
        let legs: Vec<&db::TxRow> = all.iter().filter(|t| t.pair_id == Some(pid)).collect();
        if let (Some(out), Some(inn)) = (
            legs.iter().find(|t| t.amount < 0),
            legs.iter().find(|t| t.amount >= 0),
        ) {
            input.kind = TxKind::Transfer;
            input.editing_id = Some(out.id);
            input.account_id = out.account_id;
            input.amount = fmt_input(out.amount.abs(), &out.kind);
            input.to_account_id = inn.account_id;
            input.to_amount = fmt_input(inn.amount, &inn.kind);
        }
    }
    Ok(input)
}

// ---------------------------------------------------------------- contas

pub fn create_account(conn: &Connection, name: &str, btc: bool, currency: &str) -> Result<String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        bail!("nome vazio");
    }
    if db::accounts_lite(conn)?.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
        bail!("já existe uma conta com esse nome");
    }
    let (kind, cur) = if btc {
        ("btc", "BTC".to_string())
    } else {
        let c = currency.trim().to_uppercase();
        if c.len() != 3 || !c.chars().all(|ch| ch.is_ascii_alphabetic()) {
            bail!("moeda inválida (use 3 letras, ex.: BRL)");
        }
        ("fiat", c)
    };
    db::get_or_create_account(conn, &name, kind, &cur)?;
    Ok(format!("conta criada: {name} [{cur}]"))
}

// ---------------------------------------------------------- despesas fixas

#[derive(Clone, Debug)]
pub struct FixedInput {
    pub editing_id: Option<i64>,
    pub name: String,
    pub amount: String,
    pub day: String,
    pub account_id: i64,
    pub category: String,
    pub enabled: bool,
}

pub fn save_fixed(conn: &Connection, f: &FixedInput) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        bail!("nome vazio");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow!("valor inválido (ex.: 39,90)"))?;
    let day: i64 = f.day.trim().parse().map_err(|_| anyhow!("dia inválido (1 a 28)"))?;
    if !(1..=28).contains(&day) {
        bail!("dia deve ser entre 1 e 28");
    }
    let acc = account(conn, f.account_id)?;
    let nf = db::NewFixed {
        name: name.clone(),
        amount: to_units(amount, &acc.kind),
        day,
        account_id: acc.id,
        category_id: category_id(conn, &f.category)?,
        enabled: f.enabled,
    };
    match f.editing_id {
        Some(id) => db::update_fixed(conn, id, &nf)?,
        None => {
            db::insert_fixed(conn, &nf)?;
        }
    }
    Ok(format!("despesa fixa salva: {name}"))
}

/// Lança o pagamento de uma fixa no mês (valor opcional sobrescreve o cadastrado).
pub fn pay_fixed(conn: &Connection, fixed: &db::FixedRow, month: &str, amount: Option<f64>) -> Result<i64> {
    if db::fixed_paid_map(conn, month)?.contains_key(&fixed.id) {
        bail!("'{}' já está paga em {month}", fixed.name);
    }
    let units = amount.map(|v| to_units(v, &fixed.account_kind)).unwrap_or(fixed.amount);
    let date = format!("{}-{:02}", month, fixed.day.clamp(1, 28));
    db::insert_tx(
        conn,
        &db::NewTx {
            date,
            description: fixed.name.clone(),
            category_id: fixed.category_id,
            account_id: fixed.account_id,
            amount: -units,
            excluded: false,
            pair_id: None,
            fixed_expense_id: Some(fixed.id),
            fixed_ref: Some(month.to_string()),
        },
    )
}

// ----------------------------------------------------------------- ativos

pub const ASSET_KINDS: [&str; 5] = ["Ação", "ETF", "Cripto", "Commodity", "Outro"];

#[derive(Clone, Debug)]
pub struct AssetInput {
    pub editing_id: Option<i64>,
    pub name: String,
    pub kind: String,
    pub quantity: String,
    pub price: String,
    pub currency: String,
    pub dividend: String,
    /// conta que recebe o dividendo todo dia (None = sem crédito automático)
    pub dividend_account: Option<i64>,
}

fn parse_nonneg(s: &str, what: &str, example: &str) -> Result<f64> {
    let v: f64 = s
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| anyhow!("{what} inválido(a) (ex.: {example})"))?;
    if v < 0.0 || !v.is_finite() {
        bail!("{what} inválido(a)");
    }
    Ok(v)
}

pub fn save_asset(conn: &Connection, f: &AssetInput) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        bail!("nome vazio");
    }
    let quantity = parse_nonneg(&f.quantity, "quantidade", "2,1909")?;
    let price = parse_nonneg(&f.price, "preço", "70,42")?;
    let currency = f.currency.trim().to_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        bail!("moeda inválida (3 letras, ex.: USD)");
    }
    let dividend = if f.dividend.trim().is_empty() {
        0.0
    } else {
        parse_nonneg(&f.dividend, "dividendo", "0,0502")?
    };
    let kind = if ASSET_KINDS.contains(&f.kind.as_str()) { f.kind.as_str() } else { "Outro" };
    if f.dividend_account.is_some() && dividend <= 0.0 {
        bail!("informe o dividendo por ação para creditar todo dia");
    }
    if let Some(acc) = f.dividend_account {
        if !db::accounts_lite(conn)?.iter().any(|a| a.id == acc) {
            bail!("conta do dividendo não encontrada");
        }
    }
    let id = match f.editing_id {
        Some(id) => {
            db::update_asset(conn, id, &name, kind, quantity, price, &currency, dividend)?;
            id
        }
        None => db::insert_asset(conn, &name, kind, quantity, price, &currency, dividend)?,
    };
    let before = db::assets(conn)?.into_iter().find(|a| a.id == id).and_then(|a| a.dividend_account_id);
    if before != f.dividend_account {
        // ligou ou trocou de conta: credita a partir de hoje; desligou: limpa
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let since = f.dividend_account.map(|_| today);
        db::set_asset_dividend_account(conn, id, f.dividend_account, since.as_deref())?;
    }
    Ok(format!("ativo salvo: {name}"))
}

/// Domingo de Páscoa (algoritmo de Meeus/Jones/Butcher, calendário gregoriano).
fn easter(year: i32) -> chrono::NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    chrono::NaiveDate::from_ymd_opt(year, month as u32, day as u32).unwrap()
}

/// n-ésimo dia da semana `wd` do mês (n = 1..5); n = 0 → último.
fn nth_weekday(year: i32, month: u32, wd: chrono::Weekday, n: u32) -> chrono::NaiveDate {
    use chrono::Datelike;
    if n == 0 {
        let next = if month == 12 {
            chrono::NaiveDate::from_ymd_opt(year + 1, 1, 1)
        } else {
            chrono::NaiveDate::from_ymd_opt(year, month + 1, 1)
        }
        .unwrap();
        let mut d = next - chrono::Duration::days(1);
        while d.weekday() != wd {
            d -= chrono::Duration::days(1);
        }
        return d;
    }
    let mut d = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    while d.weekday() != wd {
        d += chrono::Duration::days(1);
    }
    d + chrono::Duration::weeks((n - 1) as i64)
}

/// Feriado fixo observado pela NYSE: sábado → sexta antes, domingo → segunda depois.
fn observed(d: chrono::NaiveDate) -> chrono::NaiveDate {
    use chrono::{Datelike, Weekday};
    match d.weekday() {
        Weekday::Sat => d - chrono::Duration::days(1),
        Weekday::Sun => d + chrono::Duration::days(1),
        _ => d,
    }
}

/// Feriados da bolsa americana (NYSE/Nasdaq) no ano.
fn nyse_holidays(year: i32) -> Vec<chrono::NaiveDate> {
    use chrono::{Datelike, Weekday};
    let ymd = |m, d| chrono::NaiveDate::from_ymd_opt(year, m, d).unwrap();
    let mut v = vec![
        nth_weekday(year, 1, Weekday::Mon, 3),  // Martin Luther King Jr.
        nth_weekday(year, 2, Weekday::Mon, 3),  // Presidents' Day
        easter(year) - chrono::Duration::days(2), // Sexta-feira Santa
        nth_weekday(year, 5, Weekday::Mon, 0),  // Memorial Day
        observed(ymd(7, 4)),                    // Independência
        nth_weekday(year, 9, Weekday::Mon, 1),  // Labor Day
        nth_weekday(year, 11, Weekday::Thu, 4), // Thanksgiving
        observed(ymd(12, 25)),                  // Natal
    ];
    // Ano-novo: se cair no sábado, a NYSE não fecha a sexta anterior (31/12)
    let ny = ymd(1, 1);
    if ny.weekday() != Weekday::Sat {
        v.push(observed(ny));
    }
    if year >= 2022 {
        v.push(observed(ymd(6, 19))); // Juneteenth
    }
    v
}

/// Dia em que a bolsa do ativo abre (dividendo diário só acumula nesses dias):
/// sem sábado e domingo; ativos em USD também pulam os feriados da NYSE.
pub fn is_trading_day(date: chrono::NaiveDate, currency: &str) -> bool {
    use chrono::{Datelike, Weekday};
    if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
        return false;
    }
    if currency.eq_ignore_ascii_case("USD") {
        return !nyse_holidays(date.year()).contains(&date);
    }
    true
}

/// Dias de pregão por mês, em média (≈ 252 por ano), para estimativas mensais.
pub const TRADING_DAYS_PER_MONTH: f64 = 21.0;

/// Credita os dividendos até hoje (hora local). Mensagem curta para o rodapé, se lançou algo.
pub fn credit_dividends_today(conn: &Connection) -> Option<String> {
    match credit_dividends(conn, chrono::Local::now().date_naive()) {
        Ok(0) => None,
        Ok(1) => Some("1 dividendo lançado".into()),
        Ok(n) => Some(format!("{n} dividendos lançados")),
        Err(e) => Some(format!("dividendos: {e}")),
    }
}

/// Lança os dividendos diários (só em dias de pregão) dos ativos com crédito automático, de
/// `dividend_since` (ou do dia seguinte ao último processado) até `today`.
///
/// Valor estimado: quantidade × dividendo por ação, convertido pelo câmbio `fx`
/// e pelo preço do BTC do dia (conta bitcoin) ou em reais (conta fiat BRL).
/// Pula o dia se já houver um lançamento de dividendo desse ativo nessa conta
/// (ex.: lançado à mão). Dias processados não voltam: apagar um crédito é
/// definitivo. Devolve quantos lançamentos foram criados.
pub fn credit_dividends(conn: &Connection, today: chrono::NaiveDate) -> Result<usize> {
    const MAX_DAYS: i64 = 400;
    let accounts = db::accounts_lite(conn)?;
    let mut created = 0;
    for a in db::assets(conn)? {
        let (Some(acc_id), Some(since)) = (a.dividend_account_id, a.dividend_since.as_deref()) else {
            continue;
        };
        if a.dividend_per_share <= 0.0 || a.quantity <= 0.0 {
            continue;
        }
        let Some(acc) = accounts.iter().find(|x| x.id == acc_id) else { continue };
        let Ok(since) = chrono::NaiveDate::parse_from_str(since, "%Y-%m-%d") else { continue };
        let mut day = match a.dividend_last.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
            Some(last) => (last + chrono::Duration::days(1)).max(since),
            None => since,
        };
        day = day.max(today - chrono::Duration::days(MAX_DAYS));
        let rate = if a.currency.eq_ignore_ascii_case("BRL") {
            Some(1.0)
        } else {
            crate::report::fx_rate(conn, &a.currency)
        };
        let Some(rate) = rate else { continue }; // sem câmbio: tenta de novo depois
        let brl_per_day = a.quantity * a.dividend_per_share * rate;
        let cat = db::get_or_create_category(conn, "Rendimentos")?;
        let mut last_done: Option<chrono::NaiveDate> = None;
        while day <= today {
            let date = day.format("%Y-%m-%d").to_string();
            if !is_trading_day(day, &a.currency) {
                // fim de semana / feriado da bolsa: sem dividendo
                last_done = Some(day);
                day += chrono::Duration::days(1);
                continue;
            }
            let amount = if acc.kind == "btc" {
                match crate::report::price_on(conn, &date).filter(|p| *p > 0.0) {
                    Some(p) => (brl_per_day / p * 1e8).round() as i64,
                    None => break, // sem preço do BTC: para e tenta de novo depois
                }
            } else if acc.currency.eq_ignore_ascii_case("BRL") {
                (brl_per_day * 100.0).round() as i64
            } else {
                match crate::report::fx_rate(conn, &acc.currency).filter(|r| *r > 0.0) {
                    Some(r) => (brl_per_day / r * 100.0).round() as i64,
                    None => break,
                }
            };
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM transactions WHERE date=?1 AND (asset_id=?2 OR
                   (account_id=?3 AND lower(description) LIKE 'dividend%' AND description LIKE '%' || ?4 || '%')))",
                rusqlite::params![date, a.id, acc_id, a.name],
                |r| r.get(0),
            )?;
            if !exists && amount > 0 {
                let id = db::insert_tx(
                    conn,
                    &db::NewTx {
                        date: date.clone(),
                        description: format!("Dividendos {} ({})", a.name, day.format("%d/%m")),
                        category_id: Some(cat),
                        account_id: acc_id,
                        amount,
                        excluded: false,
                        pair_id: None,
                        fixed_expense_id: None,
                        fixed_ref: None,
                    },
                )?;
                db::set_tx_asset(conn, id, a.id)?;
                created += 1;
            }
            last_done = Some(day);
            day += chrono::Duration::days(1);
        }
        if let Some(d) = last_done {
            db::set_asset_dividend_last(conn, a.id, &d.format("%Y-%m-%d").to_string())?;
        }
    }
    Ok(created)
}

/// Valor de um ativo em centavos de BRL (câmbio `fx`; sem câmbio, 0).
pub fn asset_value_cents(conn: &Connection, a: &db::AssetRow) -> i64 {
    let rate = if a.currency.eq_ignore_ascii_case("BRL") {
        Some(1.0)
    } else {
        crate::report::fx_rate(conn, &a.currency)
    };
    rate.map(|r| (a.quantity * a.price * r * 100.0).round() as i64).unwrap_or(0)
}

// ------------------------------------------------------------ preço médio

pub const LINE_KINDS: [(&str, &str); 3] = [("buy", "Compra"), ("sell", "Venda"), ("setup", "Posição inicial")];

pub fn line_kind_label(k: &str) -> &'static str {
    LINE_KINDS.iter().find(|(id, _)| *id == k).map(|x| x.1).unwrap_or("Compra")
}

pub fn save_profile(conn: &Connection, editing_id: Option<i64>, name: &str) -> Result<String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        bail!("nome vazio");
    }
    match editing_id {
        Some(id) => db::update_profile(conn, id, &name)?,
        None => {
            db::insert_profile(conn, &name)?;
        }
    }
    Ok(format!("perfil salvo: {name}"))
}

#[derive(Clone, Debug)]
pub struct LineInput {
    pub editing_id: Option<i64>,
    pub profile_id: i64,
    pub kind: String,
    pub date: String,
    pub quantity: String,
    pub amount: String,
    pub comment: String,
}

pub fn save_line(conn: &Connection, f: &LineInput) -> Result<String> {
    let date = check_date(&f.date)?;
    let qty: i64 = f
        .quantity
        .trim()
        .replace('.', "")
        .parse()
        .map_err(|_| anyhow!("quantidade inválida (em sats, só números)"))?;
    if qty <= 0 {
        bail!("quantidade deve ser > 0");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow!("valor inválido (ex.: 100,00)"))?;
    let cents = (amount * 100.0).round() as i64;
    let kind = LINE_KINDS.iter().find(|(id, _)| *id == f.kind).map(|x| x.0).unwrap_or("buy");
    let comment = f.comment.trim().to_string();
    match f.editing_id {
        Some(id) => db::update_line(conn, id, kind, &date, qty, cents, &comment)?,
        None => {
            db::insert_line(conn, f.profile_id, kind, &date, qty, cents, &comment)?;
        }
    }
    Ok("linha salva".into())
}

/// (sats em carteira, custo em centavos, preço médio em centavos por BTC) — custo médio móvel.
pub fn profile_summary(lines: &[db::ProfileLine]) -> (i64, i64, f64) {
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
    let avg = if qty > 0 { cost as f64 / qty as f64 * 1e8 } else { 0.0 };
    (qty, cost, avg)
}

// ----------------------------------------------------------------- backup

pub fn default_backup_file(db_path: &str) -> String {
    let date = chrono::Local::now().format("%d-%m-%Y");
    let p = std::path::Path::new(db_path);
    let dir = p
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map(|d| d.to_path_buf())
        .unwrap_or_default();
    dir.join(format!("satofre-backup-{date}.satofre")).to_string_lossy().to_string()
}

pub fn make_backup(conn: &Connection, file: &str, password: &str, confirm: &str) -> Result<String> {
    let file = file.trim().to_string();
    if file.is_empty() {
        bail!("informe o arquivo de destino (ex.: E:\\satofre-backup.satofre)");
    }
    if password.is_empty() {
        bail!("senha vazia não é permitida");
    }
    if password != confirm {
        bail!("as senhas não conferem");
    }
    let path = std::path::Path::new(&file);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            bail!("pasta não encontrada: {}", parent.display());
        }
    }
    let n = crate::backup::backup(conn, &file, password)?;
    Ok(format!("backup criado: {file} ({n} tabelas)"))
}

/// Caminho padrão do banco: `satofre.db` ao lado do executável.
pub fn default_db_path() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("satofre.db");
        }
    }
    std::path::PathBuf::from("satofre.db")
}

/// Carimbo (modificação, tamanho) do arquivo do banco para detectar alterações externas.
pub fn file_stamp(path: &str) -> Option<(std::time::SystemTime, u64)> {
    if path.is_empty() {
        return None;
    }
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        let c = db::open(":memory:", None).unwrap();
        create_account(&c, "Banco", false, "BRL").unwrap();
        create_account(&c, "Carteira", true, "").unwrap();
        c
    }

    fn acc(c: &Connection, name: &str) -> i64 {
        db::find_account(c, name).unwrap().0
    }

    fn input(c: &Connection, kind: TxKind, amount: &str) -> TxInput {
        TxInput {
            editing_id: None,
            fixed_link: None,
            kind,
            date: "2026-12-17".into(),
            description: "Teste".into(),
            amount: amount.into(),
            account_id: acc(c, "Banco"),
            to_account_id: acc(c, "Carteira"),
            to_amount: "0,00079122".into(),
            category: "Serviços".into(),
            excluded: false,
        }
    }

    #[test]
    fn parse_aceita_virgula_e_rejeita_invalido() {
        assert_eq!(parse_amount("45,90"), Some(45.9));
        assert_eq!(parse_amount(" 39.90 "), Some(39.9));
        assert_eq!(parse_amount("-3"), None);
        assert_eq!(parse_amount("abc"), None);
        assert_eq!(to_units(45.9, "fiat"), 4590);
        assert_eq!(to_units(0.00079122, "btc"), 79122);
    }

    #[test]
    fn despesa_receita_e_validacao() {
        let c = mem();
        save_tx(&c, &input(&c, TxKind::Expense, "45,90")).unwrap();
        save_tx(&c, &input(&c, TxKind::Income, "100")).unwrap();
        let txs = db::transactions(&c).unwrap();
        let mut amounts: Vec<i64> = txs.iter().map(|t| t.amount).collect();
        amounts.sort();
        assert_eq!(amounts, vec![-4590, 10000]);
        let mut bad = input(&c, TxKind::Expense, "10");
        bad.date = "17/12/2026".into();
        assert!(save_tx(&c, &bad).is_err());
        bad = input(&c, TxKind::Expense, "0");
        assert!(save_tx(&c, &bad).is_err());
    }

    #[test]
    fn transferencia_cria_duas_pernas_edita_e_exclui() {
        let c = mem();
        let mut t = input(&c, TxKind::Transfer, "200");
        t.excluded = true;
        save_tx(&c, &t).unwrap();
        let txs = db::transactions(&c).unwrap();
        assert_eq!(txs.len(), 2);
        assert!(txs.iter().all(|x| x.pair_id.is_some() && x.excluded));
        assert!(txs.iter().any(|x| x.amount == -20000));
        assert!(txs.iter().any(|x| x.amount == 79122));

        // edição pela perna de entrada reconstrói a transferência inteira
        let leg_in = txs.iter().find(|x| x.amount > 0).unwrap();
        let mut e = tx_input_from(&c, leg_in).unwrap();
        assert_eq!(e.kind, TxKind::Transfer);
        assert_eq!(e.amount, "200.00");
        e.amount = "250".into();
        save_tx(&c, &e).unwrap();
        let txs = db::transactions(&c).unwrap();
        assert_eq!(txs.len(), 2);
        assert!(txs.iter().any(|x| x.amount == -25000));

        delete_tx(&c, txs[0].id).unwrap();
        assert!(db::transactions(&c).unwrap().is_empty());
    }

    #[test]
    fn despesa_fixa_paga_uma_vez_por_mes() {
        let c = mem();
        let mut f = FixedInput {
            editing_id: None,
            name: "Streaming".into(),
            amount: "39,90".into(),
            day: "31".into(),
            account_id: acc(&c, "Banco"),
            category: "Serviços".into(),
            enabled: true,
        };
        assert!(save_fixed(&c, &f).is_err(), "dia 31 deve ser rejeitado");
        f.day = "17".into();
        save_fixed(&c, &f).unwrap();
        let fixed = db::fixed_expenses(&c).unwrap().remove(0);
        pay_fixed(&c, &fixed, "2026-12", Some(45.9)).unwrap();
        assert!(pay_fixed(&c, &fixed, "2026-12", None).is_err());
        let tx = db::transactions(&c).unwrap().remove(0);
        assert_eq!(tx.amount, -4590);
        assert_eq!(tx.date, "2026-12-17");
        assert_eq!(tx.fixed_ref.as_deref(), Some("2026-12"));
        pay_fixed(&c, &fixed, "2027-01", None).unwrap();
        assert_eq!(db::transactions(&c).unwrap().iter().filter(|t| t.amount == -3990).count(), 1);
    }

    #[test]
    fn preco_medio_com_venda_mantem_custo_medio() {
        let l = |kind: &str, q: i64, a: i64| db::ProfileLine {
            id: 0,
            profile_id: 1,
            kind: kind.into(),
            date: "2026-01-01".into(),
            quantity: q,
            amount: a,
            comment: String::new(),
        };
        let lines = vec![l("buy", 100_000, 30_000), l("buy", 100_000, 50_000), l("sell", 50_000, 99_999)];
        let (qty, cost, avg) = profile_summary(&lines);
        assert_eq!(qty, 150_000);
        assert_eq!(cost, 60_000);
        assert!((avg - 40_000_000.0).abs() < 1.0); // R$ 400.000,00 por BTC
    }

    fn sata(c: &Connection, account: Option<i64>) -> AssetInput {
        AssetInput {
            editing_id: None,
            name: "SATA".into(),
            kind: "Ação".into(),
            quantity: "3,367".into(),
            price: "70".into(),
            currency: "USD".into(),
            dividend: "0,0502".into(),
            dividend_account: account.map(|_| acc(c, "Carteira")),
        }
    }

    #[test]
    fn dividendo_diario_automatico() {
        let c = mem();
        db::set_fx(&c, "USD", 5.54).unwrap();
        c.execute("INSERT INTO prices(date, btc_brl) VALUES ('2026-12-01', 253164.0)", []).unwrap();
        save_asset(&c, &sata(&c, Some(1))).unwrap();
        let id = db::assets(&c).unwrap()[0].id;
        // simula ligado desde 16/12, com 16/12 já lançado à mão
        db::set_asset_dividend_account(&c, id, Some(acc(&c, "Carteira")), Some("2026-12-16")).unwrap();
        db::insert_tx(&c, &db::NewTx {
            date: "2026-12-16".into(),
            description: "Dividendos SATA (16/12)".into(),
            category_id: None,
            account_id: acc(&c, "Carteira"),
            amount: 386,
            excluded: false,
            pair_id: None,
            fixed_expense_id: None,
            fixed_ref: None,
        })
        .unwrap();
        let d = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(credit_dividends(&c, d("2026-12-19")).unwrap(), 2); // 17 e 18; 19 é sábado
        let txs = db::transactions(&c).unwrap();
        let auto: Vec<_> = txs.iter().filter(|t| t.date == "2026-12-18").collect();
        assert_eq!(auto.len(), 1);
        assert_eq!(auto[0].amount, 370); // 3,367 × 0,0502 × 5,54 ÷ 253.164 × 1e8
        assert_eq!(auto[0].description, "Dividendos SATA (18/12)");
        // idempotente: rodar de novo não duplica
        assert_eq!(credit_dividends(&c, d("2026-12-19")).unwrap(), 0);
        // apagou um crédito: não volta
        db::delete_tx(&c, auto[0].id).unwrap();
        assert_eq!(credit_dividends(&c, d("2026-12-19")).unwrap(), 0);
        // domingo nada; segunda 21 credita; 25/12 (Natal) não
        assert_eq!(credit_dividends(&c, d("2026-12-20")).unwrap(), 0);
        assert_eq!(credit_dividends(&c, d("2026-12-21")).unwrap(), 1);
        assert_eq!(credit_dividends(&c, d("2026-12-28")).unwrap(), 4); // 22, 23, 24 e 28 (25 feriado, 26–27 fim de semana)
    }

    #[test]
    fn pregao_nyse() {
        let d = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert!(is_trading_day(d("2026-12-18"), "USD")); // sexta
        assert!(!is_trading_day(d("2026-12-19"), "USD")); // sábado
        assert!(!is_trading_day(d("2026-12-25"), "USD")); // Natal
        assert!(!is_trading_day(d("2026-11-26"), "USD")); // Thanksgiving 2026
        assert!(!is_trading_day(d("2026-04-03"), "USD")); // Sexta-feira Santa 2026
        assert!(!is_trading_day(d("2026-07-03"), "USD")); // 4/7 cai no sábado → sexta 3/7
        assert!(!is_trading_day(d("2027-01-01"), "USD")); // ano-novo
        assert!(is_trading_day(d("2027-12-31"), "USD")); // 1/1/2028 é sábado: 31/12 abre
        assert!(is_trading_day(d("2026-12-25"), "BRL")); // só fim de semana para não-USD
    }

    #[test]
    fn dividendo_automatico_exige_valor() {
        let c = mem();
        let mut f = sata(&c, Some(1));
        f.dividend = "".into();
        assert!(save_asset(&c, &f).is_err());
        // desligado não credita nada
        save_asset(&c, &sata(&c, None)).unwrap();
        let today = chrono::Local::now().date_naive();
        assert_eq!(credit_dividends(&c, today).unwrap(), 0);
    }

    #[test]
    fn conta_duplicada_e_moeda_invalida() {
        let c = mem();
        assert!(create_account(&c, "banco", false, "BRL").is_err());
        assert!(create_account(&c, "X", false, "REAL").is_err());
    }
}
