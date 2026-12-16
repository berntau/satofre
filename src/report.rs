use anyhow::Result;
use chrono::{Local, Months, NaiveDate};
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
        let p = price_on(conn, &ds).unwrap_or(now_price);
        // ativos não têm data de aquisição: ficam fora do histórico e entram só no valor de hoje
        let val = value_cents(cur.0, cur.1, p, 0);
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
    Ok(AthInfo {
        ath_cents: best_val,
        ath_date: best_val_date,
        decline_pct,
        max_stack: best_stack,
        max_stack_date: best_stack_date,
        stack_decline_pct,
        now_cents,
        now_sats,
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
    Ok(out)
}
