use anyhow::Result;
use chrono::{Datelike, Local};
use rusqlite::Connection;
use crate::db;
use super::*;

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


// ================= indicadores locais (série diária de preços) =================
