use anyhow::{anyhow, Result};
use chrono::Local;
use rusqlite::Connection;
use serde_json::{json, Value};
use crate::db;
use crate::report;

fn arg_str<'a>(args: &'a Value, k: &str) -> Option<&'a str> {
    args.get(k).and_then(|v| v.as_str())
}

fn req_str(args: &Value, k: &str) -> Result<String> {
    arg_str(args, k)
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("parâmetro obrigatório ausente: {k}"))
}

fn num(v: &Value) -> Option<f64> {
    if let Some(f) = v.as_f64() {
        return Some(f);
    }
    v.as_str().and_then(|s| s.trim().replace(',', ".").parse().ok())
}

fn arg_f64(args: &Value, k: &str) -> Option<f64> {
    args.get(k).and_then(num)
}

fn req_f64(args: &Value, k: &str) -> Result<f64> {
    arg_f64(args, k).ok_or_else(|| anyhow!("parâmetro numérico obrigatório ausente: {k}"))
}

fn req_i64(args: &Value, k: &str) -> Result<i64> {
    if let Some(i) = args.get(k).and_then(|v| v.as_i64()) {
        return Ok(i);
    }
    if let Some(f) = arg_f64(args, k) {
        return Ok(f.round() as i64);
    }
    Err(anyhow!("parâmetro inteiro obrigatório ausente: {k}"))
}

fn to_units(v: f64, kind: &str) -> i64 {
    if kind == "btc" {
        (v * 1e8).round() as i64
    } else {
        (v * 100.0).round() as i64
    }
}

fn from_units(units: i64, kind: &str) -> f64 {
    if kind == "btc" {
        units as f64 / 1e8
    } else {
        units as f64 / 100.0
    }
}

fn current_month() -> String {
    Local::now().format("%Y-%m").to_string()
}

use crate::service::profile_summary;

// ------------------------------------------------------------------ dispatch

pub(super) fn call_tool(conn: &Connection, name: &str, args: &Value) -> Result<String> {
    match name {
        "get_accounts" => {
            let bs = db::balances(conn)?;
            let arr: Vec<Value> = bs
                .iter()
                .map(|a| {
                    json!({
                        "name": a.name,
                        "kind": a.kind,
                        "currency": a.currency,
                        "balance_units": a.balance,
                        "balance": from_units(a.balance, &a.kind),
                        "formatted": db::fmt_amount(&a.kind, a.balance),
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "get_categories" => {
            let c = db::category_names(conn)?;
            Ok(json!(c).to_string())
        }
        "get_transactions" => {
            let from = arg_str(args, "from");
            let to = arg_str(args, "to");
            let account = arg_str(args, "account");
            let category = arg_str(args, "category");
            let search = arg_str(args, "search").map(|s| s.to_lowercase());
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(50) as usize;
            let mut out = Vec::new();
            for t in db::transactions(conn)? {
                if let Some(f) = from {
                    if t.date.as_str() < f {
                        continue;
                    }
                }
                if let Some(e) = to {
                    if t.date.as_str() > e {
                        continue;
                    }
                }
                if let Some(a) = account {
                    if !t.account.eq_ignore_ascii_case(a) {
                        continue;
                    }
                }
                if let Some(c) = category {
                    if !t.category.eq_ignore_ascii_case(c) {
                        continue;
                    }
                }
                if let Some(q) = &search {
                    let hay = format!(
                        "{} {} {}",
                        t.description.to_lowercase(),
                        t.category.to_lowercase(),
                        t.account.to_lowercase()
                    );
                    if !hay.contains(q) {
                        continue;
                    }
                }
                out.push(json!({
                    "id": t.id,
                    "date": t.date,
                    "description": t.description,
                    "category": t.category,
                    "account": t.account,
                    "amount_units": t.amount,
                    "amount": from_units(t.amount, &t.kind),
                    "formatted": db::fmt_amount(&t.kind, t.amount),
                    "excluded": t.excluded,
                    "pair_id": t.pair_id,
                    "fixed_expense_id": t.fixed_expense_id,
                    "fixed_ref": t.fixed_ref,
                }));
                if out.len() >= limit {
                    break;
                }
            }
            Ok(Value::Array(out).to_string())
        }
        "add_transaction" => {
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let description = req_str(args, "description")?;
            let amount = req_f64(args, "amount")?;
            let account = req_str(args, "account")?;
            let category = req_str(args, "category")?;
            let excluded = args.get("excluded").and_then(|v| v.as_bool()).unwrap_or(false);
            let (acc_id, kind) = db::find_account(conn, &account)?;
            let cat_id = db::get_or_create_category(conn, &category)?;
            let units = to_units(amount, &kind);
            let id = db::insert_tx(
                conn,
                &db::NewTx {
                    date,
                    description: description.clone(),
                    category_id: Some(cat_id),
                    account_id: acc_id,
                    amount: units,
                    excluded,
                    pair_id: None,
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            Ok(json!({"id": id, "description": description, "formatted": db::fmt_amount(&kind, units), "excluded": excluded}).to_string())
        }
        "add_transfer" => {
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let description = req_str(args, "description")?;
            let from = req_str(args, "from_account")?;
            let to = req_str(args, "to_account")?;
            let from_amount = req_f64(args, "from_amount")?;
            let to_amount = req_f64(args, "to_amount")?;
            let category = arg_str(args, "category").unwrap_or("Investimento").to_string();
            let excluded = args.get("excluded").and_then(|v| v.as_bool()).unwrap_or(true);
            let (from_id, from_kind) = db::find_account(conn, &from)?;
            let (to_id, to_kind) = db::find_account(conn, &to)?;
            if from_id == to_id {
                anyhow::bail!("conta de origem igual à de destino");
            }
            if from_amount <= 0.0 || to_amount <= 0.0 {
                anyhow::bail!("valores devem ser positivos");
            }
            let cat_id = db::get_or_create_category(conn, &category)?;
            let pid = db::next_pair_id(conn)?;
            let id1 = db::insert_tx(
                conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: Some(cat_id),
                    account_id: from_id,
                    amount: -to_units(from_amount, &from_kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            let id2 = db::insert_tx(
                conn,
                &db::NewTx {
                    date,
                    description: description.clone(),
                    category_id: Some(cat_id),
                    account_id: to_id,
                    amount: to_units(to_amount, &to_kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            Ok(json!({"pair_id": pid, "ids": [id1, id2],
                "from": format!("-{}", db::fmt_amount(&from_kind, to_units(from_amount, &from_kind))),
                "to": format!("+{}", db::fmt_amount(&to_kind, to_units(to_amount, &to_kind))),
                "excluded": excluded}).to_string())
        }
        "delete_transaction" => {
            let id = req_i64(args, "id")?;
            let pair = db::transactions(conn)?
                .into_iter()
                .find(|t| t.id == id)
                .and_then(|t| t.pair_id);
            if let Some(pid) = pair {
                db::delete_pair(conn, pid)?;
                Ok(json!({"deleted": id, "pair_id": pid, "message": "transferência excluída (2 pernas)"}).to_string())
            } else {
                db::delete_tx(conn, id)?;
                Ok(json!({"deleted": id}).to_string())
            }
        }
        "set_price" => {
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let btc_brl = req_f64(args, "btc_brl")?;
            conn.execute(
                "INSERT INTO prices(date, btc_brl) VALUES (?1,?2)
                 ON CONFLICT(date) DO UPDATE SET btc_brl = excluded.btc_brl",
                rusqlite::params![date, btc_brl],
            )?;
            Ok(json!({"date": date, "btc_brl": btc_brl}).to_string())
        }
        "set_fx" => {
            let cur = req_str(args, "currency")?;
            let brl = req_f64(args, "brl")?;
            db::set_fx(conn, &cur, brl)?;
            Ok(json!({"currency": cur.to_uppercase(), "brl": brl}).to_string())
        }
        "get_net_worth" => {
            let t = report::totals_now(conn);
            Ok(json!({
                "fiat_brl": t.fiat_cents as f64 / 100.0,
                "btc_sats": t.btc_sats,
                "btc_brl": t.price.map(|p| t.btc_sats as f64 / 1e8 * p),
                "assets_brl": t.assets_cents as f64 / 100.0,
                "assets_missing_fx": t.assets_missing_fx,
                "total_brl": t.total_brl_cents as f64 / 100.0,
                "total_sats": t.total_sats,
                "btc_price_brl": t.price,
            })
            .to_string())
        }
        "get_month_summary" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let m = report::month_report(conn, &month)?;
            let cats: Vec<Value> = m
                .by_category
                .iter()
                .map(|(c, v)| json!({"category": c, "amount_brl": *v as f64 / 100.0}))
                .collect();
            let price = report::latest_price(conn).unwrap_or(0.0);
            let btc_net_brl = (m.btc_in_sats - m.btc_out_sats) as f64 / 1e8 * price;
            let balance_all = (m.income_cents - m.expense_cents) as f64 / 100.0 + btc_net_brl;
            Ok(json!({
                "month": m.month,
                "income_brl": m.income_cents as f64 / 100.0,
                "expenses_brl": m.expense_cents as f64 / 100.0,
                "balance_brl": (m.income_cents - m.expense_cents) as f64 / 100.0,
                "btc_received_sats": m.btc_in_sats,
                "btc_sent_sats": m.btc_out_sats,
                "btc_received_brl": m.btc_in_sats as f64 / 1e8 * price,
                "btc_sent_brl": m.btc_out_sats as f64 / 1e8 * price,
                "balance_with_btc_brl": balance_all,
                "btc_bought_sats": m.btc_bought_sats,
                "btc_sold_sats": m.btc_sold_sats,
                "btc_asset_purchases_sats": m.btc_asset_sats,
                "btc_net_change_sats": m.btc_net_change_sats,
                "btc_other_sats": m.btc_other_sats,
                "btc_price_brl_used": price,
                "expenses_by_category": cats,
            })
            .to_string())
        }
        "get_indicators" => {
            let inds: Vec<Value> = report::indicators(conn)
                .iter()
                .map(|i| {
                    json!({
                        "name": i.name,
                        "value": i.value,
                        "reading": i.zone,
                        "detail": i.detail,
                        "available": i.available,
                        "source": i.source,
                        "age": i.age,
                        "stale": i.stale,
                    })
                })
                .collect();
            let rows = report::price_series(conn);
            let g = |k: &str| crate::market::get(conn, k).map(|r| r.value);
            Ok(json!({
                "btc_brl": rows.last().map(|x| x.1),
                "btc_usd": g("btc_usd"),
                "usd_brl": report::fx_rate(conn, "USD"),
                "change_pct": {
                    "1d": report::price_change(&rows, 1),
                    "7d": report::price_change(&rows, 7),
                    "30d": report::price_change(&rows, 30),
                    "1y": report::price_change(&rows, 365),
                },
                "daily_prices": rows.len(),
                "last_update": crate::market::get(conn, "last_update").map(|r| r.fetched_at),
                "indicators": inds,
            })
            .to_string())
        }
        "update_market_data" => {
            let msg = crate::market::update(conn)?;
            Ok(json!({ "message": msg }).to_string())
        }
        "get_ath" => {
            let a = report::ath_and_max(conn)?;
            Ok(json!({
                "ath_brl": a.ath_cents as f64 / 100.0,
                "ath_date": a.ath_date,
                "decline_from_ath_pct": a.decline_pct,
                "max_stack_sats": a.max_stack,
                "max_stack_date": a.max_stack_date,
                "stack_decline_pct": a.stack_decline_pct,
                "now_brl": a.now_cents as f64 / 100.0,
                "now_sats": a.now_sats,
                "max_drawdown_pct": a.max_drawdown_pct,
                "max_drawdown_date": a.max_drawdown_date,
                "days_under_water": a.days_under_water,
                "btc_price_to_hit_ath": a.btc_price_to_ath,
            })
            .to_string())
        }
        "get_fixed_expenses" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let paid = db::fixed_paid_map(conn, &month)?;
            let arr: Vec<Value> = db::fixed_expenses(conn)?
                .iter()
                .map(|f| {
                    let status = if !f.enabled {
                        "inativa"
                    } else if paid.contains_key(&f.id) {
                        "pago"
                    } else {
                        "pendente"
                    };
                    json!({
                        "id": f.id,
                        "name": f.name,
                        "amount": from_units(f.amount, &f.account_kind),
                        "formatted": db::fmt_amount(&f.account_kind, f.amount),
                        "day": f.day,
                        "account": f.account_name,
                        "category": f.category_name,
                        "enabled": f.enabled,
                        "month": month,
                        "status": status,
                        "paid_transaction_id": paid.get(&f.id),
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "add_fixed_expense" => {
            let name = req_str(args, "name")?;
            let amount = req_f64(args, "amount")?;
            let day = req_i64(args, "day")?;
            if !(1..=28).contains(&day) {
                anyhow::bail!("dia deve ser entre 1 e 28");
            }
            let account = req_str(args, "account")?;
            let category = req_str(args, "category")?;
            let (acc_id, kind) = db::find_account(conn, &account)?;
            let cat_id = db::get_or_create_category(conn, &category)?;
            let units = to_units(amount, &kind);
            let id = db::insert_fixed(
                conn,
                &db::NewFixed {
                    name: name.clone(),
                    amount: units,
                    day,
                    account_id: acc_id,
                    category_id: Some(cat_id),
                    enabled: true,
                },
            )?;
            Ok(json!({"id": id, "name": name, "formatted": db::fmt_amount(&kind, units), "day": day}).to_string())
        }
        "pay_fixed_expense" => {
            let name = req_str(args, "name")?;
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let fixed = db::fixed_expenses(conn)?
                .into_iter()
                .find(|f| f.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("despesa fixa não encontrada: {name}"))?;
            let amount_units = match arg_f64(args, "amount") {
                Some(v) => to_units(v, &fixed.account_kind),
                None => fixed.amount,
            };
            let date = format!("{}-{:02}", month, fixed.day.clamp(1, 28));
            let id = crate::service::pay_fixed(conn, &fixed, &month, arg_f64(args, "amount"))?;
            Ok(json!({"transaction_id": id, "name": fixed.name, "date": date,
                "formatted": db::fmt_amount(&fixed.account_kind, -amount_units), "month": month}).to_string())
        }
        "get_assets" => {
            let price_brl = report::latest_price(conn).unwrap_or(0.0);
            let arr: Vec<Value> = db::assets(conn)?
                .iter()
                .map(|a| {
                    let rate = if a.currency.eq_ignore_ascii_case("BRL") {
                        1.0
                    } else {
                        report::fx_rate(conn, &a.currency).unwrap_or(0.0)
                    };
                    let daily_brl = a.quantity * a.dividend_per_share * rate;
                    let daily_sats = if price_brl > 0.0 {
                        Some(daily_brl / price_brl * 1e8)
                    } else {
                        None
                    };
                    json!({
                        "name": a.name,
                        "kind": a.kind,
                        "quantity": a.quantity,
                        "price": a.price,
                        "currency": a.currency,
                        "value": a.quantity * a.price,
                        "dividend_per_share": a.dividend_per_share,
                        "daily_dividend_brl": daily_brl,
                        "daily_dividend_sats": daily_sats,
                        "monthly_dividend_sats": daily_sats.map(|s| s * crate::service::TRADING_DAYS_PER_MONTH),
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "set_asset_dividend" => {
            let name = req_str(args, "name")?;
            let div = req_f64(args, "dividend_per_share")?;
            if div < 0.0 || !div.is_finite() {
                anyhow::bail!("dividend_per_share inválido");
            }
            let assets = db::assets(conn)?;
            let a = assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("ativo não encontrado: {name}"))?;
            db::update_asset(conn, a.id, &a.name, &a.kind, a.quantity, a.price, &a.currency, div)?;
            // crédito automático: credit_account ("" desliga) e since (YYYY-MM-DD, padrão hoje)
            if let Some(acc_name) = arg_str(args, "credit_account") {
                if acc_name.trim().is_empty() {
                    db::set_asset_dividend_account(conn, a.id, None, None)?;
                } else {
                    if div <= 0.0 {
                        anyhow::bail!("dividend_per_share precisa ser > 0 para creditar todo dia");
                    }
                    let acc = db::accounts_lite(conn)?
                        .into_iter()
                        .find(|x| x.name.eq_ignore_ascii_case(acc_name.trim()))
                        .ok_or_else(|| anyhow!("conta não encontrada: {acc_name}"))?;
                    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                    let since = arg_str(args, "since").unwrap_or(&today).to_string();
                    chrono::NaiveDate::parse_from_str(&since, "%Y-%m-%d")
                        .map_err(|_| anyhow!("since inválido (use YYYY-MM-DD)"))?;
                    db::set_asset_dividend_account(conn, a.id, Some(acc.id), Some(&since))?;
                }
            }
            let credited = crate::service::credit_dividends(conn, chrono::Local::now().date_naive())?;
            let (brl, sats) = report::daily_dividend(conn);
            let a = db::assets(conn)?.into_iter().find(|x| x.id == a.id).unwrap();
            Ok(json!({"name": a.name, "dividend_per_share": div, "currency": a.currency,
                "total_daily_brl": brl, "total_daily_sats": sats,
                "credit_account_id": a.dividend_account_id, "credit_since": a.dividend_since,
                "credited_now": credited}).to_string())
        }
        "add_asset" => {
            let name = req_str(args, "name")?;
            let kind = req_str(args, "kind")?;
            let quantity = req_f64(args, "quantity")?;
            let price = req_f64(args, "price")?;
            let currency = req_str(args, "currency")?.to_uppercase();
            let dividend = arg_f64(args, "dividend_per_share").unwrap_or(0.0);
            let id = db::insert_asset(conn, &name, &kind, quantity, price, &currency, dividend)?;
            Ok(json!({"id": id, "name": name}).to_string())
        }
        "update_asset" => {
            let name = req_str(args, "name")?;
            let assets = db::assets(conn)?;
            let a = assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("ativo não encontrado: {name}"))?;
            let quantity = arg_f64(args, "quantity").unwrap_or(a.quantity);
            let price = arg_f64(args, "price").unwrap_or(a.price);
            let dividend = arg_f64(args, "dividend_per_share").unwrap_or(a.dividend_per_share);
            db::update_asset(conn, a.id, &a.name, &a.kind, quantity, price, &a.currency, dividend)?;
            Ok(json!({"name": a.name, "quantity": quantity, "price": price}).to_string())
        }
        "get_profiles" => {
            let price = report::latest_price(conn);
            let arr: Vec<Value> = db::profiles(conn)?
                .iter()
                .map(|p| {
                    let lines = db::profile_lines(conn, p.id).unwrap_or_default();
                    let (qty, cost, avg_cpb) = profile_summary(&lines);
                    let avg_brl = avg_cpb / 100.0;
                    let pct = match price {
                        Some(pr) if avg_brl > 0.0 => Some((pr / avg_brl - 1.0) * 100.0),
                        _ => None,
                    };
                    json!({
                        "name": p.name,
                        "lines": lines.len(),
                        "sats": qty,
                        "cost_brl": cost as f64 / 100.0,
                        "avg_price_brl_per_btc": avg_brl,
                        "current_price_brl_per_btc": price,
                        "result_pct": pct,
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "add_profile" => {
            let name = req_str(args, "name")?;
            let id = db::insert_profile(conn, &name)?;
            Ok(json!({"id": id, "name": name}).to_string())
        }
        "add_profile_line" => {
            let profile = req_str(args, "profile")?;
            let p = db::profiles(conn)?
                .into_iter()
                .find(|p| p.name.eq_ignore_ascii_case(&profile))
                .ok_or_else(|| anyhow!("perfil não encontrado: {profile}"))?;
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let kind = arg_str(args, "kind").unwrap_or("buy").to_lowercase();
            if !matches!(kind.as_str(), "buy" | "sell" | "setup") {
                anyhow::bail!("kind deve ser buy, sell ou setup");
            }
            let sats = req_i64(args, "sats")?;
            if sats <= 0 {
                anyhow::bail!("sats deve ser > 0");
            }
            let amount_brl = req_f64(args, "amount_brl")?;
            let cents = (amount_brl * 100.0).round() as i64;
            let comment = arg_str(args, "comment").unwrap_or("");
            let id = db::insert_line(conn, p.id, &kind, &date, sats, cents, comment)?;
            Ok(json!({"id": id, "profile": p.name, "sats": sats, "amount_brl": amount_brl}).to_string())
        }
        "get_monthly_totals" => {
            let end_month = arg_str(args, "end_month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let n = args.get("months").and_then(|v| v.as_i64()).unwrap_or(12).clamp(1, 48) as usize;
            let arr: Vec<Value> = report::monthly_totals(conn, &end_month, n)?
                .into_iter()
                .map(|m| json!({
                    "month": m.month,
                    "total_brl": if m.total_cents >= 0 { Some(m.total_cents as f64 / 100.0) } else { None },
                    "pct_prev_month": m.pct_prev_month,
                    "pct_prev_year": m.pct_prev_year,
                    "income_brl": m.income_cents as f64 / 100.0,
                    "expenses_brl": m.expense_cents as f64 / 100.0,
                    "btc_bought_sats": m.btc_bought_sats,
                    "btc_sold_sats": m.btc_sold_sats,
                    "btc_income_sats": m.btc_income_sats,
                    "btc_expense_sats": m.btc_expense_sats,
                }))
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "get_wealth_series" => {
            let end_month = arg_str(args, "end_month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let n = args.get("months").and_then(|v| v.as_i64()).unwrap_or(12).clamp(1, 48) as usize;
            let arr: Vec<Value> = report::monthly_series(conn, &end_month, n)?
                .into_iter()
                .map(|r| json!({
                    "month": r.month,
                    "total_brl": if r.value_cents >= 0 { Some(r.value_cents as f64 / 100.0) } else { None },
                    "btc_sats": if r.btc_sats >= 0 { Some(r.btc_sats) } else { None },
                }))
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "get_burn_rate" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let b = report::burn_rate(conn, &month)?;
            Ok(json!({
                "month": b.month,
                "spent_so_far_brl": b.spent_cents as f64 / 100.0,
                "days_elapsed": b.days_elapsed,
                "days_in_month": b.days_in_month,
                "avg_daily_brl": b.avg_daily_cents as f64 / 100.0,
                "projected_month_end_brl": b.projected_cents.map(|p| p as f64 / 100.0),
                "median_month_12m_brl": b.median_cents as f64 / 100.0,
                "vs_median_pct": b.vs_median_pct,
            })
            .to_string())
        }
        "get_fixed_vs_variable" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let f = report::fixed_vs_variable(conn, &month)?;
            let total = (f.fixed_cents + f.variable_cents).max(1);
            Ok(json!({
                "month": month,
                "fixed_brl": f.fixed_cents as f64 / 100.0,
                "variable_brl": f.variable_cents as f64 / 100.0,
                "fixed_pct": f.fixed_cents as f64 / total as f64 * 100.0,
                "variable_pct": f.variable_cents as f64 / total as f64 * 100.0,
            })
            .to_string())
        }
        "get_statistics" => {
            let st = report::statistics(conn)?;
            let sm = report::stack_metrics(conn);
            let t = report::totals_now(conn);
            let usd = report::fx_rate(conn, "USD").filter(|r| *r > 0.0).map(|r| t.total_brl_cents as f64 / 100.0 / r);
            Ok(json!({
                "median_expenses_12m_brl": st.median_expenses_cents as f64 / 100.0,
                "median_expenses_prev_12m_brl": st.median_prev_cents as f64 / 100.0,
                "median_expenses_yoy_pct": st.yoy_pct,
                "median_expenses_12m_sats": st.median_sats,
                "wealth_coverage_months": st.coverage_months,
                "stack_sats": sm.sats,
                "stack_pct_of_supply": sm.pct_supply,
                "people_with_same_stack": sm.people_same_stack,
                "total_usd": usd,
            })
            .to_string())
        }
        "get_sats_metrics" => {
            let end_month = arg_str(args, "end_month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let n = args.get("months").and_then(|v| v.as_i64()).unwrap_or(12).clamp(1, 48) as usize;
            let arr: Vec<Value> = report::sats_metrics(conn, &end_month, n)?
                .into_iter()
                .map(|m| json!({
                    "month": m.month,
                    "earned_sats": m.earned_sats,
                    "spent_sats": m.spent_sats,
                    "bought_sats": m.bought_sats,
                    "sold_sats": m.sold_sats,
                    "stack_velocity_sats": m.velocity_sats,
                }))
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "set_excluded_category" => {
            let name = req_str(args, "name")?;
            let excluded = args.get("excluded").and_then(|v| v.as_bool()).unwrap_or(true);
            if excluded {
                conn.execute("INSERT OR IGNORE INTO excluded_categories(name) VALUES (?1)", [&name])?;
            } else {
                conn.execute("DELETE FROM excluded_categories WHERE name = ?1 COLLATE NOCASE", [&name])?;
            }
            Ok(json!({"name": name, "excluded": excluded, "all": db::excluded_categories(conn)?}).to_string())
        }
        other => Err(anyhow!("ferramenta desconhecida: {other}")),
    }
}
