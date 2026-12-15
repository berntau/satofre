use anyhow::{anyhow, Result};
use rusqlite::{params, Connection};

pub fn open(path: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    init_schema(&conn)?;
    Ok(conn)
}

pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
    CREATE TABLE IF NOT EXISTS accounts(
      id INTEGER PRIMARY KEY,
      name TEXT UNIQUE NOT NULL,
      kind TEXT NOT NULL,            -- 'fiat' | 'btc'
      currency TEXT NOT NULL,        -- BRL, USD, BTC ...
      initial INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE IF NOT EXISTS categories(
      id INTEGER PRIMARY KEY,
      name TEXT UNIQUE NOT NULL
    );
    CREATE TABLE IF NOT EXISTS transactions(
      id INTEGER PRIMARY KEY,
      date TEXT NOT NULL,
      description TEXT NOT NULL DEFAULT '',
      category_id INTEGER REFERENCES categories(id),
      account_id INTEGER NOT NULL REFERENCES accounts(id),
      amount INTEGER NOT NULL,       -- cents (fiat) or sats (btc); signed
      excluded INTEGER NOT NULL DEFAULT 0,
      notes TEXT,
      pair_id INTEGER               -- liga as duas pernas de uma transferência
    );
    CREATE TABLE IF NOT EXISTS prices(
      date TEXT PRIMARY KEY,
      btc_brl REAL NOT NULL
    );
    CREATE TABLE IF NOT EXISTS assets(
      id INTEGER PRIMARY KEY,
      name TEXT UNIQUE NOT NULL,
      kind TEXT NOT NULL,
      quantity REAL NOT NULL,
      price REAL NOT NULL,
      currency TEXT NOT NULL DEFAULT 'USD'
    );
    CREATE TABLE IF NOT EXISTS fixed_expenses(
      id INTEGER PRIMARY KEY,
      name TEXT NOT NULL,
      amount_cents INTEGER NOT NULL,
      day INTEGER NOT NULL,
      account_id INTEGER REFERENCES accounts(id),
      category_id INTEGER REFERENCES categories(id),
      enabled INTEGER NOT NULL DEFAULT 1
    );
    "#,
    )?;
    // migração para bancos criados antes da coluna pair_id existir
    let has_pair = {
        let mut stmt = conn.prepare("PRAGMA table_info(transactions)")?;
        let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
        cols.filter_map(|c| c.ok()).any(|c| c == "pair_id")
    };
    if !has_pair {
        conn.execute_batch("ALTER TABLE transactions ADD COLUMN pair_id INTEGER")?;
    }
    Ok(())
}

pub fn get_or_create_account(conn: &Connection, name: &str, kind: &str, currency: &str) -> Result<i64> {
    if let Ok(id) = conn.query_row("SELECT id FROM accounts WHERE name=?1", [name], |r| r.get(0)) {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO accounts(name, kind, currency) VALUES (?1,?2,?3)",
        params![name, kind, currency],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn get_or_create_category(conn: &Connection, name: &str) -> Result<i64> {
    if let Ok(id) = conn.query_row("SELECT id FROM categories WHERE name=?1", [name], |r| r.get(0)) {
        return Ok(id);
    }
    conn.execute("INSERT INTO categories(name) VALUES (?1)", params![name])?;
    Ok(conn.last_insert_rowid())
}

pub fn find_account(conn: &Connection, name: &str) -> Result<(i64, String)> {
    conn.query_row(
        "SELECT id, kind FROM accounts WHERE name=?1 COLLATE NOCASE",
        [name],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(|_| anyhow!("conta não encontrada: {name}"))
}

#[derive(Debug, Clone)]
pub struct AccountLite {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub currency: String,
}

pub fn accounts_lite(conn: &Connection) -> Result<Vec<AccountLite>> {
    let mut stmt = conn.prepare("SELECT id, name, kind, currency FROM accounts ORDER BY kind DESC, name")?;
    let rows = stmt.query_map([], |r| {
        Ok(AccountLite {
            id: r.get(0)?,
            name: r.get(1)?,
            kind: r.get(2)?,
            currency: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn category_names(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM categories ORDER BY name")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

#[derive(Debug, Clone)]
pub struct AccountBalance {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub currency: String,
    pub balance: i64,
}

pub fn balances(conn: &Connection) -> Result<Vec<AccountBalance>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.kind, a.currency, COALESCE(SUM(t.amount),0)
         FROM accounts a LEFT JOIN transactions t ON t.account_id = a.id
         GROUP BY a.id ORDER BY a.kind DESC, a.name",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(AccountBalance {
            id: r.get(0)?,
            name: r.get(1)?,
            kind: r.get(2)?,
            currency: r.get(3)?,
            balance: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

#[derive(Debug, Clone)]
pub struct TxRow {
    pub id: i64,
    pub date: String,
    pub description: String,
    pub category: String,
    pub category_id: Option<i64>,
    pub account: String,
    pub account_id: i64,
    pub kind: String,
    pub amount: i64,
    pub excluded: bool,
    pub pair_id: Option<i64>,
}

pub fn transactions(conn: &Connection) -> Result<Vec<TxRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.date, t.description, COALESCE(c.name,''), t.category_id, a.name, t.account_id,
                a.kind, t.amount, t.excluded, t.pair_id
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         JOIN accounts a ON a.id = t.account_id
         ORDER BY t.date DESC, t.id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(TxRow {
            id: r.get(0)?,
            date: r.get(1)?,
            description: r.get(2)?,
            category: r.get(3)?,
            category_id: r.get(4)?,
            account: r.get(5)?,
            account_id: r.get(6)?,
            kind: r.get(7)?,
            amount: r.get(8)?,
            excluded: r.get::<_, i64>(9)? != 0,
            pair_id: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

#[derive(Debug, Clone)]
pub struct NewTx {
    pub date: String,
    pub description: String,
    pub category_id: Option<i64>,
    pub account_id: i64,
    pub amount: i64,
    pub excluded: bool,
    pub pair_id: Option<i64>,
}

pub fn insert_tx(conn: &Connection, t: &NewTx) -> Result<i64> {
    conn.execute(
        "INSERT INTO transactions(date, description, category_id, account_id, amount, excluded, pair_id)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            t.date,
            t.description,
            t.category_id,
            t.account_id,
            t.amount,
            if t.excluded { 1 } else { 0 },
            t.pair_id
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_tx(conn: &Connection, id: i64, t: &NewTx) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET date=?1, description=?2, category_id=?3, account_id=?4,
         amount=?5, excluded=?6, pair_id=?7 WHERE id=?8",
        params![
            t.date,
            t.description,
            t.category_id,
            t.account_id,
            t.amount,
            if t.excluded { 1 } else { 0 },
            t.pair_id,
            id
        ],
    )?;
    Ok(())
}

pub fn delete_tx(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM transactions WHERE id=?1", [id])?;
    Ok(())
}

pub fn delete_pair(conn: &Connection, pair_id: i64) -> Result<()> {
    conn.execute("DELETE FROM transactions WHERE pair_id=?1", [pair_id])?;
    Ok(())
}

pub fn next_pair_id(conn: &Connection) -> Result<i64> {
    let v: i64 = conn.query_row("SELECT COALESCE(MAX(pair_id),0)+1 FROM transactions", [], |r| r.get(0))?;
    Ok(v)
}

pub fn latest_price(conn: &Connection, on_or_before: &str) -> Result<Option<f64>> {
    let p = conn
        .query_row(
            "SELECT btc_brl FROM prices WHERE date <= ?1 ORDER BY date DESC LIMIT 1",
            [on_or_before],
            |r| r.get::<_, f64>(0),
        )
        .ok();
    Ok(p)
}

pub fn fmt_brl(cents: i64) -> String {
    let neg = cents < 0;
    let v = cents.unsigned_abs();
    let reais = v / 100;
    let cent = v % 100;
    let digits = reais.to_string();
    let mut out = String::new();
    let n = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    format!("R$ {}{},{:02}", if neg { "-" } else { "" }, out, cent)
}

pub fn fmt_amount(kind: &str, amount: i64) -> String {
    if kind == "btc" {
        format!("{} sats", amount)
    } else {
        fmt_brl(amount)
    }
}

#[derive(Debug, Clone)]
pub struct AssetRow {
    pub name: String,
    pub kind: String,
    pub quantity: f64,
    pub price: f64,
    pub currency: String,
}

pub fn assets(conn: &Connection) -> Result<Vec<AssetRow>> {
    let mut stmt = conn.prepare("SELECT name, kind, quantity, price, currency FROM assets ORDER BY name")?;
    let rows = stmt.query_map([], |r| {
        Ok(AssetRow {
            name: r.get(0)?,
            kind: r.get(1)?,
            quantity: r.get(2)?,
            price: r.get(3)?,
            currency: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

#[derive(Debug, Clone)]
pub struct FixedRow {
    pub name: String,
    pub amount_cents: i64,
    pub day: i64,
    pub enabled: bool,
}

pub fn fixed_expenses(conn: &Connection) -> Result<Vec<FixedRow>> {
    let mut stmt = conn.prepare("SELECT name, amount_cents, day, enabled FROM fixed_expenses ORDER BY day, name")?;
    let rows = stmt.query_map([], |r| {
        Ok(FixedRow {
            name: r.get(0)?,
            amount_cents: r.get(1)?,
            day: r.get(2)?,
            enabled: r.get::<_, i64>(3)? != 0,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}
