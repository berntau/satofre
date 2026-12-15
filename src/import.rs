use anyhow::{anyhow, Result};
use rusqlite::{params, Connection};

use crate::db;

/// O export do Valt não carrega a flag "excluded"; quando a coluna não existe,
/// inferimos pelo histórico conhecido (aportes/transferências).
const EXCLUDED_HINTS: &[&str] = &[
    "saldo inicial",
    "aporte inicial",
    "consolidação",
    "depósito",
    "venda de btc para usdt",
    "transferência",
];

fn is_excluded(description: &str) -> bool {
    let d = description.to_lowercase();
    EXCLUDED_HINTS.iter().any(|h| d.contains(h))
}

fn parse_account(s: &str) -> Result<(String, String)> {
    let l = s
        .rfind('[')
        .ok_or_else(|| anyhow!("conta sem [MOEDA]: '{s}'"))?;
    let r = s
        .rfind(']')
        .ok_or_else(|| anyhow!("conta sem ]: '{s}'"))?;
    let name = s[..l].trim().to_string();
    let cur = s[l + 1..r].trim().to_string();
    Ok((name, cur))
}

fn to_units(amount: f64, kind: &str) -> i64 {
    if kind == "btc" {
        (amount * 1e8).round() as i64
    } else {
        (amount * 100.0).round() as i64
    }
}

fn fmt_units(amount: i64, kind: &str) -> String {
    if kind == "btc" {
        format!("{:.8}", amount as f64 / 1e8)
    } else {
        format!("{:.2}", amount as f64 / 100.0)
    }
}

fn acct_label(name: &str, kind: &str, currency: &str) -> String {
    if kind == "btc" {
        format!("{name} [btc]")
    } else {
        format!("{name} [{currency}]")
    }
}

pub fn import_csv(conn: &mut Connection, path: &str) -> Result<(usize, usize)> {
    let mut rdr = csv::ReaderBuilder::new().flexible(true).from_path(path)?;
    let headers: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim().trim_start_matches('\u{feff}').to_lowercase())
        .collect();
    let col = |name: &str| headers.iter().position(|h| h == name);
    let i_date = col("date").unwrap_or(0);
    let i_desc = col("description").unwrap_or(1);
    let i_amt = col("amount").unwrap_or(2);
    let i_acc = col("account").unwrap_or(3);
    let i_to_acc = col("to_account");
    let i_to_amt = col("to_amount");
    let i_cat = col("category").unwrap_or(6);
    let i_excl = col("excluded");

    let tx = conn.transaction()?;
    let mut imported = 0usize;
    let mut skipped = 0usize;

    for rec in rdr.records() {
        let rec = match rec {
            Ok(r) => r,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let get = |i: usize| rec.get(i).unwrap_or("").trim().to_string();
        let date = get(i_date);
        let description = get(i_desc);
        let amount_s = get(i_amt).replace(',', ".");
        let account_s = get(i_acc);
        let to_account_s = i_to_acc.map(get).unwrap_or_default();
        let to_amount_s = i_to_amt.map(|i| get(i).replace(',', ".")).unwrap_or_default();
        let category = get(i_cat);

        let amount: f64 = match amount_s.parse() {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let (acc_name, acc_cur) = match parse_account(&account_s) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let acc_kind = if acc_cur.eq_ignore_ascii_case("btc") { "btc" } else { "fiat" };
        let acc_id = db::get_or_create_account(&tx, &acc_name, acc_kind, &acc_cur)?;
        let cat_id = if category.is_empty() {
            None
        } else {
            Some(db::get_or_create_category(&tx, &category)?)
        };
        let excluded: i64 = if let Some(ix) = i_excl {
            let v = get(ix).to_lowercase();
            if matches!(v.as_str(), "1" | "true" | "yes" | "sim" | "s") { 1 } else { 0 }
        } else if is_excluded(&description) {
            1
        } else {
            0
        };

        tx.execute(
            "INSERT INTO transactions(date, description, category_id, account_id, amount, excluded)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![date, description, cat_id, acc_id, to_units(amount, acc_kind), excluded],
        )?;
        let first_tx_id = tx.last_insert_rowid();
        imported += 1;

        // Transferência: segunda perna (ligada por pair_id)
        if !to_account_s.is_empty() {
            if let Ok((to_name, to_cur)) = parse_account(&to_account_s) {
                let to_kind = if to_cur.eq_ignore_ascii_case("btc") { "btc" } else { "fiat" };
                let to_id = db::get_or_create_account(&tx, &to_name, to_kind, &to_cur)?;
                let to_amount: f64 = to_amount_s.parse().unwrap_or(-amount);
                // liga as duas pernas que acabaram de ser inseridas
                let pid = db::next_pair_id(&tx)?;
                tx.execute(
                    "UPDATE transactions SET pair_id=?1 WHERE id=?2",
                    params![pid, first_tx_id],
                )?;
                tx.execute(
                    "INSERT INTO transactions(date, description, category_id, account_id, amount, excluded, pair_id)
                     VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![date, description, cat_id, to_id, to_units(to_amount, to_kind), excluded, pid],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok((imported, skipped))
}

pub fn export_csv(conn: &Connection, path: &str) -> Result<usize> {
    let mut wtr = csv::Writer::from_path(path)?;
    wtr.write_record([
        "date", "description", "amount", "account", "to_account", "to_amount", "category", "excluded",
    ])?;
    let mut stmt = conn.prepare(
        "SELECT t.date, t.description, a.name, a.kind, a.currency, t.amount,
                COALESCE(c.name,''), t.excluded
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         ORDER BY t.date, t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let mut n = 0usize;
    for row in rows {
        let (date, desc, acc_name, kind, currency, amount, cat, excl) = row?;
        wtr.write_record([
            date,
            desc,
            fmt_units(amount, &kind),
            acct_label(&acc_name, &kind, &currency),
            String::new(),
            String::new(),
            cat,
            if excl != 0 { "1".into() } else { "0".into() },
        ])?;
        n += 1;
    }
    wtr.flush()?;
    Ok(n)
}
