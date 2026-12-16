use anyhow::Result;
use chrono::{Datelike, Local, Months, NaiveDate};
use rusqlite::Connection;
use std::collections::HashMap;

use crate::db;

pub fn latest_price(conn: &Connection) -> Option<f64> {
    db::latest_price(conn, "9999-12-31").ok().flatten()
}

pub fn fx_rate(conn: &Connection, cur: &str) -> Option<f64> {
    conn.query_row(
        "SELECT brl FROM fx WHERE currency=?1",
        [cur.to_uppercase()],
        |r| r.get::<_, f64>(0),
    )
    .ok()
}

/// Valor dos ativos em centavos de BRL; devolve também as moedas sem câmbio cadastrado.
pub fn assets_value_brl(conn: &Connection) -> (i64, Vec<String>) {
    let assets = db::assets(conn).unwrap_or_default();
    let mut total = 0.0f64;
    let mut missing: Vec<String> = Vec::new();
    for a in &assets {
        let v = a.quantity * a.price;
        if a.currency.eq_ignore_ascii_case("BRL") {
            total += v;
        } else if let Some(r) = fx_rate(conn, &a.currency) {
            total += v * r;
        } else if !missing.contains(&a.currency) {
            missing.push(a.currency.clone());
        }
    }
    ((total * 100.0).round() as i64, missing)
}

/// Estimativa de dividendos por dia: (BRL por dia, sats por dia).
pub fn daily_dividend(conn: &Connection) -> (f64, Option<f64>) {
    let assets = db::assets(conn).unwrap_or_default();
    let mut brl = 0.0f64;
    for a in &assets {
        if a.dividend_per_share <= 0.0 {
            continue;
        }
        let rate = if a.currency.eq_ignore_ascii_case("BRL") {
            1.0
        } else {
            fx_rate(conn, &a.currency).unwrap_or(0.0)
        };
        brl += a.quantity * a.dividend_per_share * rate;
    }
    let sats = latest_price(conn)
        .filter(|p| *p > 0.0)
        .map(|p| brl / p * 1e8);
    (brl, sats)
}

pub struct Totals {
    pub fiat_cents: i64,
    pub btc_sats: i64,
    pub assets_cents: i64,
    pub assets_missing_fx: Vec<String>,
    pub total_brl_cents: i64,
    pub total_sats: i64,
    pub price: Option<f64>,
}

pub fn totals_now(conn: &Connection) -> Totals {
    let bs = db::balances(conn).unwrap_or_default();
    let mut fiat_cents = 0i64;
    let mut btc_sats = 0i64;
    for a in &bs {
        if a.kind == "btc" {
            btc_sats += a.balance;
        } else if a.currency.eq_ignore_ascii_case("BRL") {
            fiat_cents += a.balance;
        }
    }
    let (assets_cents, missing) = assets_value_brl(conn);
    let price = latest_price(conn);
    let (total_brl_cents, total_sats) = match price {
        Some(p) if p > 0.0 => {
            let brl = (fiat_cents + assets_cents) as f64 / 100.0 + btc_sats as f64 / 1e8 * p;
            let sats = btc_sats + (((fiat_cents + assets_cents) as f64 / 100.0 / p) * 1e8) as i64;
            ((brl * 100.0).round() as i64, sats)
        }
        _ => (fiat_cents + assets_cents, btc_sats),
    };
    Totals {
        fiat_cents,
        btc_sats,
        assets_cents,
        assets_missing_fx: missing,
        total_brl_cents,
        total_sats,
        price,
    }
}

/// Preço do BTC em BRL numa data: último preço <= data; se não houver, o mais antigo conhecido.
pub fn price_on(conn: &Connection, date: &str) -> Option<f64> {
    if let Ok(p) = conn.query_row(
        "SELECT btc_brl FROM prices WHERE date <= ?1 ORDER BY date DESC LIMIT 1",
        [date],
        |r| r.get::<_, f64>(0),
    ) {
        return Some(p);
    }
    conn.query_row("SELECT btc_brl FROM prices ORDER BY date ASC LIMIT 1", [], |r| {
        r.get::<_, f64>(0)
    })
    .ok()
}

#[derive(Clone)]
pub struct DayPoint {
    pub date: String,
    pub fiat_cents: i64,
    pub btc_sats: i64,
}

/// Saldos acumulados ao fim de cada dia que teve movimento.
pub fn daily_points(conn: &Connection) -> Result<Vec<DayPoint>> {
    let mut stmt = conn.prepare(
        "SELECT t.date, a.kind, a.currency, t.amount
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         ORDER BY t.date, t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    let mut pts: Vec<DayPoint> = Vec::new();
    let mut fiat = 0i64;
    let mut sats = 0i64;
    let mut cur_date = String::new();
    for row in rows {
        let (d, kind, cur, amt) = row?;
        if d != cur_date {
            if !cur_date.is_empty() {
                pts.push(DayPoint {
                    date: cur_date.clone(),
                    fiat_cents: fiat,
                    btc_sats: sats,
                });
            }
            cur_date = d;
        }
        if kind == "btc" {
            sats += amt;
        } else if cur.eq_ignore_ascii_case("BRL") {
            fiat += amt;
        }
    }
    if !cur_date.is_empty() {
        pts.push(DayPoint {
            date: cur_date,
            fiat_cents: fiat,
            btc_sats: sats,
        });
    }
    Ok(pts)
}

pub struct AthInfo {
    pub ath_cents: i64,
    pub ath_date: String,
    pub decline_pct: f64,
    pub max_stack: i64,
    pub max_stack_date: String,
    pub stack_decline_pct: f64,
    pub now_cents: i64,
    pub now_sats: i64,
    pub max_drawdown_pct: f64,
    pub max_drawdown_date: String,
    pub days_under_water: i64,
    pub btc_price_to_ath: Option<f64>,
}

fn value_cents(fiat: i64, sats: i64, price: f64, assets: i64) -> i64 {
    fiat + assets + (sats as f64 / 1e8 * price * 100.0).round() as i64
}

pub fn ath_and_max(conn: &Connection) -> Result<AthInfo> {
    let pts = daily_points(conn)?;
    let assets = assets_value_brl(conn).0;
    let now_price = latest_price(conn).unwrap_or(0.0);
    let today = Local::now().date_naive();

    if pts.is_empty() {
        let t = totals_now(conn);
        return Ok(AthInfo {
            ath_cents: t.total_brl_cents,
            ath_date: today.to_string(),
            decline_pct: 0.0,
            max_stack: t.btc_sats,
            max_stack_date: today.to_string(),
            stack_decline_pct: 0.0,
            now_cents: t.total_brl_cents,
            now_sats: t.btc_sats,
            max_drawdown_pct: 0.0,
            max_drawdown_date: today.to_string(),
            days_under_water: 0,
            btc_price_to_ath: None,
        });
    }

    let start = NaiveDate::parse_from_str(&pts[0].date, "%Y-%m-%d")
        .unwrap_or_else(|_| Local::now().date_naive());
    let mut idx = 0usize;
    let mut cur = (0i64, 0i64);
    let mut best_val = i64::MIN;
    let mut best_val_date = String::new();
    let mut best_stack = 0i64;
    let mut best_stack_date = String::new();
    let mut peak = i64::MIN;
    let mut max_dd_pct = 0.0f64;
    let mut max_dd_date = String::new();
    let mut last_fiat = 0i64;
    let mut last_sats = 0i64;
    let mut d = start;
    loop {
        if d > today {
            break;
        }
        let ds = d.format("%Y-%m-%d").to_string();
        while idx < pts.len() && pts[idx].date.as_str() <= ds.as_str() {
            cur = (pts[idx].fiat_cents, pts[idx].btc_sats);
            idx += 1;
        }
        last_fiat = cur.0;
        last_sats = cur.1;
        let p = price_on(conn, &ds).unwrap_or(now_price);
        // ativos não têm data de aquisição: ficam fora do histórico e entram só no valor de hoje
        let val = value_cents(cur.0, cur.1, p, 0);
        if val > peak {
            peak = val;
        }
        if peak > 0 {
            let dd = (val as f64 / peak as f64 - 1.0) * 100.0;
            if dd < max_dd_pct {
                max_dd_pct = dd;
                max_dd_date = ds.clone();
            }
        }
        if val > best_val {
            best_val = val;
            best_val_date = ds.clone();
        }
        if cur.1 > best_stack {
            best_stack = cur.1;
            best_stack_date = ds.clone();
        }
        d = match d.succ_opt() {
            Some(nd) if nd > d => nd,
            _ => break,
        };
    }

    let price_now = price_on(conn, &today.format("%Y-%m-%d").to_string()).unwrap_or(now_price);
    let now_cents = value_cents(cur.0, cur.1, price_now, 0) + assets;
    let now_sats = cur.1;
    let decline_pct = if best_val > 0 {
        (now_cents as f64 / best_val as f64 - 1.0) * 100.0
    } else {
        0.0
    };
    let stack_decline_pct = if best_stack > 0 {
        (now_sats as f64 / best_stack as f64 - 1.0) * 100.0
    } else {
        0.0
    };
    let ath_date_nd = NaiveDate::parse_from_str(&best_val_date, "%Y-%m-%d").ok();
    let days_under_water = ath_date_nd
        .map(|d0| (today - d0).num_days().max(0))
        .unwrap_or(0);
    // preço do BTC necessário para o patrimônio (contas + ativos + BTC) voltar ao ATH
    let btc_price_to_ath = if last_sats > 0 && price_now > 0.0 {
        let need_cents = best_val - last_fiat - assets;
        let need_brl = need_cents as f64 / 100.0;
        let p = need_brl / (last_sats as f64 / 1e8);
        if p > 0.0 { Some(p) } else { None }
    } else {
        None
    };
    Ok(AthInfo {
        ath_cents: best_val,
        ath_date: best_val_date,
        decline_pct,
        max_stack: best_stack,
        max_stack_date: best_stack_date,
        stack_decline_pct,
        now_cents,
        now_sats,
        max_drawdown_pct: max_dd_pct,
        max_drawdown_date: max_dd_date,
        days_under_water,
        btc_price_to_ath,
    })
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

pub struct MonthReport {
    pub month: String,
    pub income_cents: i64,
    pub expense_cents: i64,
    pub btc_in_sats: i64,
    pub btc_out_sats: i64,
    pub btc_bought_sats: i64,
    pub btc_sold_sats: i64,
    pub btc_asset_sats: i64,
    pub btc_net_change_sats: i64,
    pub btc_other_sats: i64,
    pub by_category: Vec<(String, i64)>,
    pub income_by_category: Vec<(String, i64)>,
}

pub fn month_report(conn: &Connection, month: &str) -> Result<MonthReport> {
    let mut stmt = conn.prepare(
        "SELECT t.amount, a.kind, a.currency, COALESCE(c.name, '(sem categoria)'), t.excluded, t.pair_id
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE substr(t.date, 1, 7) = ?1",
    )?;
    let rows = stmt.query_map([month], |r| {
        Ok((
            r.get::<_, i64>(0)?,      // amount
            r.get::<_, String>(1)?,   // kind
            r.get::<_, String>(2)?,   // currency
            r.get::<_, String>(3)?,   // category
            r.get::<_, i64>(4)? != 0, // excluded
            r.get::<_, Option<i64>>(5)?, // pair_id
        ))
    })?;
    let all: Vec<(i64, String, String, String, bool, Option<i64>)> =
        rows.collect::<std::result::Result<Vec<_>, _>>()?;

    // parceiro de cada perna de transferência (para saber se é fiat <-> btc)
    let mut pair_kinds: HashMap<i64, Vec<String>> = HashMap::new();
    for (_, kind, _, _, _, pid) in &all {
        if let Some(p) = pid {
            pair_kinds.entry(*p).or_default().push(kind.clone());
        }
    }

    let mut income = 0i64;
    let mut expense = 0i64;
    let mut btc_in = 0i64;
    let mut btc_out = 0i64;
    let mut btc_bought = 0i64;
    let mut btc_sold = 0i64;
    let mut btc_asset = 0i64;
    let mut btc_net = 0i64;
    let mut cats: HashMap<String, i64> = HashMap::new();
    let mut inc_cats: HashMap<String, i64> = HashMap::new();

    for (amount, kind, cur, cat, excluded, pid) in &all {
        if kind == "btc" {
            btc_net += amount;
        }
        if *excluded {
            // transferências entre contas próprias e compras de ativos
            if let Some(p) = pid {
                let kinds = pair_kinds.get(p).cloned().unwrap_or_default();
                let has_fiat = kinds.iter().any(|k| k == "fiat");
                if kind == "btc" && has_fiat {
                    if *amount > 0 {
                        btc_bought += amount;
                    } else {
                        btc_sold += -amount;
                    }
                }
            } else if kind == "btc" && *amount < 0 && cat == "Investimento" {
                btc_asset += -amount;
            }
            continue;
        }
        if kind == "btc" {
            if *amount > 0 {
                btc_in += amount;
            } else {
                btc_out += -amount;
            }
        } else if cur.eq_ignore_ascii_case("BRL") {
            if *amount > 0 {
                income += amount;
                *inc_cats.entry(cat.clone()).or_insert(0) += amount;
            } else {
                expense += -amount;
                *cats.entry(cat.clone()).or_insert(0) += -amount;
            }
        }
    }
    let accounted = btc_in - btc_out + btc_bought - btc_sold - btc_asset;
    let btc_other = btc_net - accounted;
    let mut by_cat: Vec<(String, i64)> = cats.into_iter().collect();
    by_cat.sort_by(|a, b| b.1.cmp(&a.1));
    let mut income_by_cat: Vec<(String, i64)> = inc_cats.into_iter().collect();
    income_by_cat.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(MonthReport {
        month: month.to_string(),
        income_cents: income,
        expense_cents: expense,
        btc_in_sats: btc_in,
        btc_out_sats: btc_out,
        btc_bought_sats: btc_bought,
        btc_sold_sats: btc_sold,
        btc_asset_sats: btc_asset,
        btc_net_change_sats: btc_net,
        btc_other_sats: btc_other,
        by_category: by_cat,
        income_by_category: income_by_cat,
    })
}

pub struct MonthRow {
    pub month: String,
    pub value_cents: i64,
    pub btc_sats: i64,
}

fn nearest_price(conn: &Connection, date: NaiveDate) -> Option<f64> {
    // último preço cadastrado EM OU ANTES da data, desde que não seja velho demais (≤ 60 dias)
    let mut stmt = conn.prepare("SELECT date, btc_brl FROM prices").ok()?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))
        .ok()?;
    let mut best: Option<(i64, f64)> = None;
    for (d, p) in rows.flatten() {
        if let Ok(nd) = NaiveDate::parse_from_str(&d, "%Y-%m-%d") {
            let diff = (date - nd).num_days();
            if (0..=60).contains(&diff) && best.map(|(bd, _)| diff < bd).unwrap_or(true) {
                best = Some((diff, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Série mensal: `value_cents = -1` e `btc_sats = -1` significam "sem dados" (mês futuro ou sem preço do BTC perto do fim do mês).
pub fn monthly_series(conn: &Connection, end_month: &str, n: usize) -> Result<Vec<MonthRow>> {
    let pts = daily_points(conn)?;
    let (assets, _) = assets_value_brl(conn);
    let snaps = db::snapshots(conn)?;
    let today = Local::now().date_naive();
    let cur_month = today.format("%Y-%m").to_string();

    let mut months: Vec<String> = Vec::new();
    let mut cur = end_month.to_string();
    for _ in 0..n {
        months.push(cur.clone());
        cur = shift_month(&cur, -1);
    }
    months.reverse();

    let mut out = Vec::new();
    for m in months {
        let first = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d")
            .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        if first > today {
            out.push(MonthRow {
                month: m,
                value_cents: -1,
                btc_sats: -1,
            });
            continue;
        }
        let next = first.checked_add_months(Months::new(1)).unwrap_or(first);
        let mut end = next.pred_opt().unwrap_or(first);
        if end > today {
            end = today;
        }
        let end_s = end.format("%Y-%m-%d").to_string();
        let (fiat, sats) = pts
            .iter()
            .rev()
            .find(|p| p.date.as_str() <= end_s.as_str())
            .map(|p| (p.fiat_cents, p.btc_sats))
            .unwrap_or((0, 0));
        // 1) snapshot de patrimônio gravado até 7 dias antes do fim do mês
        let snap = snaps.iter().rev().find(|sn| {
            sn.date.as_str() <= end_s.as_str()
                && NaiveDate::parse_from_str(&sn.date, "%Y-%m-%d")
                    .map(|sd| (end - sd).num_days() <= 7)
                    .unwrap_or(false)
        });
        if let Some(sn) = snap {
            out.push(MonthRow {
                month: m,
                value_cents: sn.total_cents,
                btc_sats: sn.btc_sats,
            });
            continue;
        }
        if true {
            match nearest_price(conn, end) {
                Some(p) => {
                    let assets_incl = if m == cur_month { assets } else { 0 };
                    out.push(MonthRow {
                        month: m,
                        value_cents: value_cents(fiat, sats, p, assets_incl),
                        btc_sats: sats,
                    });
                }
                None => out.push(MonthRow {
                    month: m,
                    value_cents: -1,
                    btc_sats: sats,
                }),
            }
        }
    }
    Ok(out)
}


// ================= snapshots =================

pub fn save_today_snapshot(conn: &Connection) -> Result<()> {
    let bs = db::balances(conn)?;
    let mut fiat = 0i64;
    let mut sats = 0i64;
    for a in &bs {
        if a.kind == "btc" {
            sats += a.balance;
        } else if a.currency.eq_ignore_ascii_case("BRL") {
            fiat += a.balance;
        }
    }
    let (assets, _) = assets_value_brl(conn);
    let today = Local::now().format("%Y-%m-%d").to_string();
    let price = price_on(conn, &today);
    let total = value_cents(fiat, sats, price.unwrap_or(0.0), assets);
    if let Ok(snaps) = db::snapshots(conn) {
        if let Some(last) = snaps.last() {
            if last.date == today
                && last.fiat_cents == fiat
                && last.btc_sats == sats
                && last.assets_cents == assets
                && last.total_cents == total
                && last.btc_brl == price
            {
                return Ok(());
            }
        }
    }
    db::upsert_snapshot(
        conn,
        &db::SnapshotRow {
            date: today,
            fiat_cents: fiat,
            btc_sats: sats,
            assets_cents: assets,
            btc_brl: price,
            total_cents: total,
        },
    )?;
    Ok(())
}

/// Cria snapshots históricos para datas que têm preço cadastrado e ainda não têm snapshot.
pub fn backfill_snapshots(conn: &Connection) -> Result<usize> {
    let pts = daily_points(conn)?;
    let existing: std::collections::HashSet<String> =
        db::snapshots(conn)?.into_iter().map(|s| s.date).collect();
    let today = Local::now().date_naive();
    let mut stmt = conn.prepare("SELECT date, btc_brl FROM prices ORDER BY date")?;
    let rows: Vec<(String, f64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .filter_map(|r| r.ok())
        .collect();
    let mut added = 0usize;
    for (d, p) in rows {
        if existing.contains(&d) {
            continue;
        }
        let Ok(nd) = NaiveDate::parse_from_str(&d, "%Y-%m-%d") else {
            continue;
        };
        if nd >= today {
            continue; // hoje é atualizado por save_today_snapshot
        }
        let (fiat, sats) = pts
            .iter()
            .rev()
            .find(|pt| pt.date.as_str() <= d.as_str())
            .map(|pt| (pt.fiat_cents, pt.btc_sats))
            .unwrap_or((0, 0));
        let total = value_cents(fiat, sats, p, 0);
        db::upsert_snapshot(
            conn,
            &db::SnapshotRow {
                date: d,
                fiat_cents: fiat,
                btc_sats: sats,
                assets_cents: 0,
                btc_brl: Some(p),
                total_cents: total,
            },
        )?;
        added += 1;
    }
    Ok(added)
}

pub fn update_snapshots(conn: &Connection) -> Result<()> {
    let _ = backfill_snapshots(conn)?;
    save_today_snapshot(conn)?;
    Ok(())
}

// ================= stack / estatísticas / burn rate / etc. =================

pub struct StackMetrics {
    pub sats: i64,
    pub pct_supply: f64,
    pub people_same_stack: i64,
}

pub fn stack_metrics(conn: &Connection) -> StackMetrics {
    let t = totals_now(conn);
    let supply = 21_000_000i64 * 100_000_000;
    StackMetrics {
        sats: t.btc_sats,
        pct_supply: t.btc_sats as f64 / supply as f64 * 100.0,
        people_same_stack: (supply / t.btc_sats.max(1)).max(1),
    }
}

pub fn month_price(conn: &Connection, month: &str) -> Option<f64> {
    let end = month_end(month);
    // prioridade: snapshot do mês; senão preço até 60 dias antes
    if let Ok(snaps) = db::snapshots(conn) {
        if let Some(sn) = snaps.iter().rev().find(|s| {
            s.date.starts_with(month) && s.btc_brl.is_some()
        }) {
            return sn.btc_brl;
        }
    }
    nearest_price(conn, end).or_else(|| price_on(conn, &end.format("%Y-%m-%d").to_string()))
}

fn month_end(month: &str) -> NaiveDate {
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let next = first.checked_add_months(Months::new(1)).unwrap_or(first);
    next.pred_opt().unwrap_or(first)
}

fn is_excluded_category(cat: &str, excluded: &[String]) -> bool {
    excluded.iter().any(|c| c.eq_ignore_ascii_case(cat))
}

/// Despesas fiat de um mês (opcionalmente filtrando categorias excluídas).
fn fiat_expenses(conn: &Connection, month: &str, excluded_cats: &[String]) -> i64 {
    let mut stmt = match conn.prepare(
        "SELECT t.amount, COALESCE(c.name, '')
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE substr(t.date,1,7) = ?1 AND t.excluded = 0 AND a.kind = 'fiat'
           AND a.currency = 'BRL' AND t.amount < 0",
    ) {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let rows = stmt
        .query_map([month], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .ok();
    let mut total = 0i64;
    if let Some(rows) = rows {
        for (amt, cat) in rows.flatten() {
            if !is_excluded_category(&cat, excluded_cats) {
                total += -amt;
            }
        }
    }
    total
}

fn median(vals: &mut Vec<i64>) -> i64 {
    if vals.is_empty() {
        return 0;
    }
    vals.sort();
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2
    }
}

pub struct Statistics {
    pub median_expenses_cents: i64,
    pub median_sats: Option<i64>,
    pub median_prev_cents: i64,
    pub yoy_pct: Option<f64>,
    pub coverage_months: f64,
}

pub fn statistics(conn: &Connection) -> Result<Statistics> {
    let excluded = db::excluded_categories(conn)?;
    let today = Local::now().date_naive();
    let cur_m = today.format("%Y-%m").to_string();
    let mut months = Vec::new();
    let mut m = cur_m.clone();
    for _ in 0..24 {
        months.push(m.clone());
        m = shift_month(&m, -1);
    }
    months.reverse();
    let (prev12, last12) = months.split_at(12);

    let vals_last: Vec<i64> = last12.iter().map(|mm| fiat_expenses(conn, mm, &excluded)).collect();
    let vals_prev: Vec<i64> = prev12.iter().map(|mm| fiat_expenses(conn, mm, &excluded)).collect();
    let med_last = median(&mut vals_last.clone());
    let med_prev = median(&mut vals_prev.clone());

    let mut sats_vals: Vec<i64> = Vec::new();
    for mm in last12.iter() {
        let exp = fiat_expenses(conn, mm, &excluded);
        if exp > 0 {
            if let Some(p) = month_price(conn, mm) {
                if p > 0.0 {
                    sats_vals.push((exp as f64 / 100.0 / p * 1e8).round() as i64);
                }
            }
        }
    }
    let median_sats = if sats_vals.is_empty() {
        None
    } else {
        Some(median(&mut sats_vals.clone()))
    };

    let t = totals_now(conn);
    let coverage_months = if med_last > 0 {
        (t.total_brl_cents as f64 / 100.0) / (med_last as f64 / 100.0)
    } else {
        0.0
    };
    let yoy_pct = if med_prev > 0 {
        Some((med_last as f64 / med_prev as f64 - 1.0) * 100.0)
    } else {
        None
    };
    Ok(Statistics {
        median_expenses_cents: med_last,
        median_sats,
        median_prev_cents: med_prev,
        yoy_pct,
        coverage_months,
    })
}

pub struct BurnRate {
    pub month: String,
    pub spent_cents: i64,
    pub avg_daily_cents: i64,
    pub projected_cents: Option<i64>,
    pub median_cents: i64,
    pub vs_median_pct: Option<f64>,
    pub days_elapsed: i64,
    pub days_in_month: i64,
}

pub fn burn_rate(conn: &Connection, month: &str) -> Result<BurnRate> {
    let excluded = db::excluded_categories(conn)?;
    let spent = fiat_expenses(conn, month, &excluded);
    let today = Local::now().date_naive();
    let cur_month = today.format("%Y-%m").to_string();
    let last_day = month_end(month).day() as i64;
    let days_elapsed = if month == cur_month {
        today.day() as i64
    } else if month < cur_month.as_str() {
        last_day
    } else {
        0
    };
    let avg_daily = if days_elapsed > 0 { spent / days_elapsed } else { 0 };
    let projected = if days_elapsed >= 5 {
        Some(avg_daily * last_day)
    } else if month < cur_month.as_str() && days_elapsed > 0 {
        Some(spent)
    } else {
        None
    };
    let stats = statistics(conn)?;
    let median_c = stats.median_expenses_cents;
    let vs_median = if median_c > 0 {
        projected.map(|p| (p as f64 / median_c as f64 - 1.0) * 100.0)
    } else {
        None
    };
    Ok(BurnRate {
        month: month.to_string(),
        spent_cents: spent,
        avg_daily_cents: avg_daily,
        projected_cents: projected,
        median_cents: median_c,
        vs_median_pct: vs_median,
        days_elapsed,
        days_in_month: last_day,
    })
}

pub struct FixedVsVariable {
    pub fixed_cents: i64,
    pub variable_cents: i64,
}

pub fn fixed_vs_variable(conn: &Connection, month: &str) -> Result<FixedVsVariable> {
    let excluded = db::excluded_categories(conn)?;
    let mut stmt = conn.prepare(
        "SELECT t.amount, COALESCE(c.name,''), t.fixed_expense_id
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE substr(t.date,1,7) = ?1 AND t.excluded = 0 AND a.kind = 'fiat'
           AND a.currency = 'BRL' AND t.amount < 0",
    )?;
    let rows = stmt.query_map([month], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    let mut fixed = 0i64;
    let mut variable = 0i64;
    for (amt, cat, fx) in rows.flatten() {
        if is_excluded_category(&cat, &excluded) {
            continue;
        }
        if fx.is_some() {
            fixed += -amt;
        } else {
            variable += -amt;
        }
    }
    Ok(FixedVsVariable {
        fixed_cents: fixed,
        variable_cents: variable,
    })
}

pub struct MonthTotal {
    pub month: String,
    pub total_cents: i64,
    pub pct_prev_month: Option<f64>,
    pub pct_prev_year: Option<f64>,
    pub income_cents: i64,
    pub expense_cents: i64,
    pub btc_bought_sats: i64,
    pub btc_sold_sats: i64,
    pub btc_income_sats: i64,
    pub btc_expense_sats: i64,
}

pub fn monthly_totals(conn: &Connection, end_month: &str, n: usize) -> Result<Vec<MonthTotal>> {
    // série mais longa para permitir % vs ano anterior
    let series = monthly_series(conn, end_month, n + 12)?;
    let n_series = series.len();
    let start_display = n_series.saturating_sub(n);
    let mut out = Vec::new();
    for i in start_display..n_series {
        let m = &series[i];
        let pct_prev_month = if i > 0 && series[i - 1].value_cents > 0 && m.value_cents >= 0 {
            Some((m.value_cents as f64 / series[i - 1].value_cents as f64 - 1.0) * 100.0)
        } else {
            None
        };
        let pct_prev_year = if i >= 12 && series[i - 12].value_cents > 0 && m.value_cents >= 0 {
            Some((m.value_cents as f64 / series[i - 12].value_cents as f64 - 1.0) * 100.0)
        } else {
            None
        };
        let mr = month_report(conn, &m.month)?;
        out.push(MonthTotal {
            month: m.month.clone(),
            total_cents: m.value_cents,
            pct_prev_month,
            pct_prev_year,
            income_cents: mr.income_cents,
            expense_cents: mr.expense_cents,
            btc_bought_sats: mr.btc_bought_sats,
            btc_sold_sats: mr.btc_sold_sats,
            btc_income_sats: mr.btc_in_sats,
            btc_expense_sats: mr.btc_out_sats,
        });
    }
    Ok(out)
}

pub struct SatsMonth {
    pub month: String,
    pub earned_sats: i64,
    pub spent_sats: i64,
    pub bought_sats: i64,
    pub sold_sats: i64,
    pub velocity_sats: i64,
}

pub fn sats_metrics(conn: &Connection, end_month: &str, n: usize) -> Result<Vec<SatsMonth>> {
    let mut months = Vec::new();
    let mut m = end_month.to_string();
    for _ in 0..n {
        months.push(m.clone());
        m = shift_month(&m, -1);
    }
    months.reverse();
    let mut out = Vec::new();
    for mm in months {
        let mr = month_report(conn, &mm)?;
        let price = month_price(conn, &mm).unwrap_or(0.0);
        let fiat_in_sats = if price > 0.0 {
            (mr.income_cents as f64 / 100.0 / price * 1e8).round() as i64
        } else {
            0
        };
        let fiat_out_sats = if price > 0.0 {
            (mr.expense_cents as f64 / 100.0 / price * 1e8).round() as i64
        } else {
            0
        };
        let earned = mr.btc_in_sats + fiat_in_sats;
        let spent = mr.btc_out_sats + fiat_out_sats;
        let velocity = earned - spent + mr.btc_bought_sats - mr.btc_sold_sats;
        out.push(SatsMonth {
            month: mm,
            earned_sats: earned,
            spent_sats: spent,
            bought_sats: mr.btc_bought_sats,
            sold_sats: mr.btc_sold_sats,
            velocity_sats: velocity,
        });
    }
    Ok(out)
}
