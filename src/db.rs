use anyhow::{anyhow, Result};
use rusqlite::{params, Connection};
use std::collections::HashMap;

pub fn open(path: &str, password: Option<&str>) -> Result<Connection> {
    let conn = Connection::open(path)?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(3));
    if is_encrypted_file(path) {
        let pw = password.ok_or_else(|| anyhow!("banco criptografado — senha necessária"))?;
        conn.execute_batch(&format!("PRAGMA key = '{}';", esc_sql(pw)))?;
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
            .map_err(|_| anyhow!("senha incorreta"))?;
    }
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    init_schema(&conn)?;
    Ok(conn)
}

fn esc_sql(s: &str) -> String {
    s.replace('\'', "''")
}

/// Detecta se o arquivo existe e não começa com o cabeçalho padrão do SQLite (portanto é SQLCipher).
pub fn is_encrypted_file(path: &str) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 16];
    match f.read(&mut hdr) {
        Ok(n) if n >= 16 => hdr != *b"SQLite format 3\0",
        _ => false,
    }
}

/// Cria uma cópia criptografada (SQLCipher) do banco em texto claro e substitui o arquivo.
pub fn encrypt_file(path: &str, password: &str) -> Result<()> {
    if is_encrypted_file(path) {
        anyhow::bail!("o banco já está criptografado");
    }
    let tmp = format!("{path}.enc.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let conn = Connection::open(path)?;
        conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS enc KEY '{}';
             SELECT sqlcipher_export('enc');
             DETACH DATABASE enc;",
            esc_sql(&tmp),
            esc_sql(password)
        ))?;
    }
    {
        let c2 = Connection::open(&tmp)?;
        c2.execute_batch(&format!("PRAGMA key = '{}';", esc_sql(password)))?;
        c2.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
    }
    let bak = format!("{path}.pre-encrypt.bak");
    std::fs::rename(path, &bak)?;
    std::fs::rename(&tmp, path)?;
    println!("banco criptografado (SQLCipher). Cópia em texto claro guardada em {bak} — apague quando confirmar.");
    Ok(())
}

/// Converte um banco criptografado de volta para texto claro.
pub fn decrypt_file(path: &str, password: &str) -> Result<()> {
    if !is_encrypted_file(path) {
        anyhow::bail!("o banco não está criptografado");
    }
    let tmp = format!("{path}.dec.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let conn = Connection::open(path)?;
        conn.execute_batch(&format!("PRAGMA key = '{}';", esc_sql(password)))?;
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
            .map_err(|_| anyhow!("senha incorreta"))?;
        conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS plain KEY '';
             SELECT sqlcipher_export('plain');
             DETACH DATABASE plain;",
            esc_sql(&tmp)
        ))?;
    }
    {
        let c2 = Connection::open(&tmp)?;
        c2.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
    }
    let bak = format!("{path}.enc.bak");
    std::fs::rename(path, &bak)?;
    std::fs::rename(&tmp, path)?;
    println!("banco descriptografado. Cópia criptografada antiga em {bak}.");
    Ok(())
}

/// Troca a senha do banco aberto (PRAGMA rekey).
pub fn rekey(conn: &Connection, new_password: &str) -> Result<()> {
    conn.execute_batch(&format!("PRAGMA rekey = '{}';", esc_sql(new_password)))?;
    Ok(())
}

fn add_column_if_missing(conn: &Connection, table: &str, col: &str, ddl: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|c| c.ok())
        .collect();
    if !cols.iter().any(|c| c == col) {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {ddl}"))?;
    }
    Ok(())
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
      pair_id INTEGER,              -- liga as duas pernas de uma transferência
      fixed_expense_id INTEGER,     -- despesa fixa que originou o lançamento
      fixed_ref TEXT                -- mês de referência 'YYYY-MM'
    );
    CREATE TABLE IF NOT EXISTS prices(
      date TEXT PRIMARY KEY,
      btc_brl REAL NOT NULL
    );
    CREATE TABLE IF NOT EXISTS fx(
      currency TEXT PRIMARY KEY,
      brl REAL NOT NULL
    );
    CREATE TABLE IF NOT EXISTS assets(
      id INTEGER PRIMARY KEY,
      name TEXT UNIQUE NOT NULL,
      kind TEXT NOT NULL,
      quantity REAL NOT NULL,
      price REAL NOT NULL,
      currency TEXT NOT NULL DEFAULT 'USD'
    );
    CREATE TABLE IF NOT EXISTS wealth_snapshots(
      date TEXT PRIMARY KEY,
      fiat_cents INTEGER NOT NULL,
      btc_sats INTEGER NOT NULL,
      assets_cents INTEGER NOT NULL,
      btc_brl REAL,
      total_cents INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS excluded_categories(
      name TEXT PRIMARY KEY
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
    CREATE TABLE IF NOT EXISTS profiles(
      id INTEGER PRIMARY KEY,
      name TEXT UNIQUE NOT NULL,
      visible INTEGER NOT NULL DEFAULT 1
    );
    CREATE TABLE IF NOT EXISTS profile_lines(
      id INTEGER PRIMARY KEY,
      profile_id INTEGER NOT NULL REFERENCES profiles(id),
      kind TEXT NOT NULL DEFAULT 'buy',   -- buy | sell | setup
      date TEXT NOT NULL,
      quantity INTEGER NOT NULL,          -- sats
      amount INTEGER NOT NULL,            -- centavos de BRL (total pago/recebido)
      comment TEXT NOT NULL DEFAULT ''
    );
    "#,
    )?;
    // migrações para bancos criados em versões anteriores
    add_column_if_missing(conn, "transactions", "pair_id", "pair_id INTEGER")?;
    add_column_if_missing(conn, "transactions", "fixed_expense_id", "fixed_expense_id INTEGER")?;
    add_column_if_missing(conn, "transactions", "fixed_ref", "fixed_ref TEXT")?;
    add_column_if_missing(conn, "assets", "dividend_per_share", "dividend_per_share REAL")?;
    // crédito automático de dividendos: conta que recebe, início e último dia processado
    add_column_if_missing(conn, "assets", "dividend_account_id", "dividend_account_id INTEGER")?;
    add_column_if_missing(conn, "assets", "dividend_since", "dividend_since TEXT")?;
    add_column_if_missing(conn, "assets", "dividend_last", "dividend_last TEXT")?;
    add_column_if_missing(conn, "transactions", "asset_id", "asset_id INTEGER")?;
    crate::market::init_schema(conn)?;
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
#[allow(dead_code)]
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
#[allow(dead_code)]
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
    pub fixed_expense_id: Option<i64>,
    pub fixed_ref: Option<String>,
}

pub fn transactions(conn: &Connection) -> Result<Vec<TxRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.date, t.description, COALESCE(c.name,''), t.category_id, a.name, t.account_id,
                a.kind, t.amount, t.excluded, t.pair_id, t.fixed_expense_id, t.fixed_ref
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
            fixed_expense_id: r.get(11)?,
            fixed_ref: r.get(12)?,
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
    pub fixed_expense_id: Option<i64>,
    pub fixed_ref: Option<String>,
}

pub fn insert_tx(conn: &Connection, t: &NewTx) -> Result<i64> {
    conn.execute(
        "INSERT INTO transactions(date, description, category_id, account_id, amount, excluded, pair_id, fixed_expense_id, fixed_ref)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            t.date,
            t.description,
            t.category_id,
            t.account_id,
            t.amount,
            if t.excluded { 1 } else { 0 },
            t.pair_id,
            t.fixed_expense_id,
            t.fixed_ref
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[allow(dead_code)]
pub fn update_tx(conn: &Connection, id: i64, t: &NewTx) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET date=?1, description=?2, category_id=?3, account_id=?4,
         amount=?5, excluded=?6, pair_id=?7, fixed_expense_id=?8, fixed_ref=?9 WHERE id=?10",
        params![
            t.date,
            t.description,
            t.category_id,
            t.account_id,
            t.amount,
            if t.excluded { 1 } else { 0 },
            t.pair_id,
            t.fixed_expense_id,
            t.fixed_ref,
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

pub fn set_fx(conn: &Connection, currency: &str, brl: f64) -> Result<()> {
    conn.execute(
        "INSERT INTO fx(currency, brl) VALUES (?1,?2)
         ON CONFLICT(currency) DO UPDATE SET brl = excluded.brl",
        params![currency.to_uppercase(), brl],
    )?;
    Ok(())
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
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub quantity: f64,
    pub price: f64,
    pub currency: String,
    pub dividend_per_share: f64,
    /// conta que recebe o dividendo automático (None = desligado)
    pub dividend_account_id: Option<i64>,
    /// primeiro dia a creditar (YYYY-MM-DD)
    pub dividend_since: Option<String>,
    /// último dia já processado (YYYY-MM-DD)
    pub dividend_last: Option<String>,
}

pub fn assets(conn: &Connection) -> Result<Vec<AssetRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, kind, quantity, price, currency, dividend_per_share,
                dividend_account_id, dividend_since, dividend_last FROM assets ORDER BY name",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(AssetRow {
            id: r.get(0)?,
            name: r.get(1)?,
            kind: r.get(2)?,
            quantity: r.get(3)?,
            price: r.get(4)?,
            currency: r.get(5)?,
            dividend_per_share: r.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
            dividend_account_id: r.get(7)?,
            dividend_since: r.get(8)?,
            dividend_last: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn insert_asset(
    conn: &Connection,
    name: &str,
    kind: &str,
    quantity: f64,
    price: f64,
    currency: &str,
    dividend_per_share: f64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO assets(name, kind, quantity, price, currency, dividend_per_share) VALUES (?1,?2,?3,?4,?5,?6)",
        params![name, kind, quantity, price, currency, dividend_per_share],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_asset(
    conn: &Connection,
    id: i64,
    name: &str,
    kind: &str,
    quantity: f64,
    price: f64,
    currency: &str,
    dividend_per_share: f64,
) -> Result<()> {
    conn.execute(
        "UPDATE assets SET name=?1, kind=?2, quantity=?3, price=?4, currency=?5, dividend_per_share=?6 WHERE id=?7",
        params![name, kind, quantity, price, currency, dividend_per_share, id],
    )?;
    Ok(())
}

/// Liga/desliga o crédito automático de dividendos de um ativo.
pub fn set_asset_dividend_account(
    conn: &Connection,
    id: i64,
    account_id: Option<i64>,
    since: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE assets SET dividend_account_id=?1, dividend_since=?2, dividend_last=NULL WHERE id=?3",
        params![account_id, since, id],
    )?;
    Ok(())
}

pub fn set_asset_dividend_last(conn: &Connection, id: i64, last: &str) -> Result<()> {
    conn.execute("UPDATE assets SET dividend_last=?1 WHERE id=?2", params![last, id])?;
    Ok(())
}

pub fn set_tx_asset(conn: &Connection, tx_id: i64, asset_id: i64) -> Result<()> {
    conn.execute("UPDATE transactions SET asset_id=?1 WHERE id=?2", params![asset_id, tx_id])?;
    Ok(())
}

pub fn delete_asset(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM assets WHERE id=?1", [id])?;
    Ok(())
}

// ---------------- perfis de preço médio ----------------

#[derive(Debug, Clone)]
pub struct Profile {
    pub id: i64,
    pub name: String,
}

pub fn profiles(conn: &Connection) -> Result<Vec<Profile>> {
    let mut stmt = conn.prepare("SELECT id, name FROM profiles ORDER BY name")?;
    let rows = stmt.query_map([], |r| Ok(Profile { id: r.get(0)?, name: r.get(1)? }))?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn insert_profile(conn: &Connection, name: &str) -> Result<i64> {
    conn.execute("INSERT INTO profiles(name) VALUES (?1)", [name])?;
    Ok(conn.last_insert_rowid())
}

pub fn update_profile(conn: &Connection, id: i64, name: &str) -> Result<()> {
    conn.execute("UPDATE profiles SET name=?1 WHERE id=?2", params![name, id])?;
    Ok(())
}

pub fn delete_profile(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM profile_lines WHERE profile_id=?1", [id])?;
    conn.execute("DELETE FROM profiles WHERE id=?1", [id])?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ProfileLine {
    pub id: i64,
    pub profile_id: i64,
    pub kind: String,
    pub date: String,
    pub quantity: i64,
    pub amount: i64,
    pub comment: String,
}

pub fn profile_lines(conn: &Connection, profile_id: i64) -> Result<Vec<ProfileLine>> {
    let mut stmt = conn.prepare(
        "SELECT id, profile_id, kind, date, quantity, amount, comment
         FROM profile_lines WHERE profile_id=?1 ORDER BY date, id",
    )?;
    let rows = stmt.query_map([profile_id], |r| {
        Ok(ProfileLine {
            id: r.get(0)?,
            profile_id: r.get(1)?,
            kind: r.get(2)?,
            date: r.get(3)?,
            quantity: r.get(4)?,
            amount: r.get(5)?,
            comment: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn insert_line(
    conn: &Connection,
    profile_id: i64,
    kind: &str,
    date: &str,
    quantity: i64,
    amount: i64,
    comment: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO profile_lines(profile_id, kind, date, quantity, amount, comment)
         VALUES (?1,?2,?3,?4,?5,?6)",
        params![profile_id, kind, date, quantity, amount, comment],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_line(
    conn: &Connection,
    id: i64,
    kind: &str,
    date: &str,
    quantity: i64,
    amount: i64,
    comment: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE profile_lines SET kind=?1, date=?2, quantity=?3, amount=?4, comment=?5 WHERE id=?6",
        params![kind, date, quantity, amount, comment, id],
    )?;
    Ok(())
}

pub fn delete_line(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM profile_lines WHERE id=?1", [id])?;
    Ok(())
}

// ---------------- despesas fixas ----------------

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FixedRow {
    pub id: i64,
    pub name: String,
    pub amount: i64,
    pub day: i64,
    pub account_id: i64,
    pub account_name: String,
    pub account_kind: String,
    pub account_currency: String,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub enabled: bool,
}

pub fn fixed_expenses(conn: &Connection) -> Result<Vec<FixedRow>> {
    let mut stmt = conn.prepare(
        "SELECT f.id, f.name, f.amount_cents, f.day, f.account_id, COALESCE(a.name,''),
                COALESCE(a.kind,'fiat'), COALESCE(a.currency,'BRL'), f.category_id,
                COALESCE(c.name,''), f.enabled
         FROM fixed_expenses f
         LEFT JOIN accounts a ON a.id = f.account_id
         LEFT JOIN categories c ON c.id = f.category_id
         ORDER BY f.day, f.name",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(FixedRow {
            id: r.get(0)?,
            name: r.get(1)?,
            amount: r.get(2)?,
            day: r.get(3)?,
            account_id: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
            account_name: r.get(5)?,
            account_kind: r.get(6)?,
            account_currency: r.get(7)?,
            category_id: r.get(8)?,
            category_name: r.get(9)?,
            enabled: r.get::<_, i64>(10)? != 0,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub struct NewFixed {
    pub name: String,
    pub amount: i64,
    pub day: i64,
    pub account_id: i64,
    pub category_id: Option<i64>,
    pub enabled: bool,
}

pub fn insert_fixed(conn: &Connection, f: &NewFixed) -> Result<i64> {
    conn.execute(
        "INSERT INTO fixed_expenses(name, amount_cents, day, account_id, category_id, enabled)
         VALUES (?1,?2,?3,?4,?5,?6)",
        params![f.name, f.amount, f.day, f.account_id, f.category_id, if f.enabled { 1 } else { 0 }],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_fixed(conn: &Connection, id: i64, f: &NewFixed) -> Result<()> {
    conn.execute(
        "UPDATE fixed_expenses SET name=?1, amount_cents=?2, day=?3, account_id=?4, category_id=?5, enabled=?6
         WHERE id=?7",
        params![f.name, f.amount, f.day, f.account_id, f.category_id, if f.enabled { 1 } else { 0 }, id],
    )?;
    Ok(())
}

pub fn delete_fixed(conn: &Connection, id: i64) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET fixed_expense_id=NULL, fixed_ref=NULL WHERE fixed_expense_id=?1",
        [id],
    )?;
    conn.execute("DELETE FROM fixed_expenses WHERE id=?1", [id])?;
    Ok(())
}

/// Mapa fixed_expense_id -> transaction_id para as ocorrências pagas no mês `month` (YYYY-MM).
pub fn fixed_paid_map(conn: &Connection, month: &str) -> Result<HashMap<i64, i64>> {
    let mut stmt = conn.prepare(
        "SELECT fixed_expense_id, id FROM transactions
         WHERE fixed_ref = ?1 AND fixed_expense_id IS NOT NULL",
    )?;
    let rows = stmt.query_map([month], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let mut map = HashMap::new();
    for r in rows {
        let (fid, tid) = r?;
        map.insert(fid, tid);
    }
    Ok(map)
}


// ---------------- snapshots e filtros de relatório ----------------

#[derive(Debug, Clone)]
pub struct SnapshotRow {
    pub date: String,
    pub fiat_cents: i64,
    pub btc_sats: i64,
    pub assets_cents: i64,
    pub btc_brl: Option<f64>,
    pub total_cents: i64,
}

pub fn upsert_snapshot(conn: &Connection, s: &SnapshotRow) -> Result<()> {
    conn.execute(
        "INSERT INTO wealth_snapshots(date, fiat_cents, btc_sats, assets_cents, btc_brl, total_cents)
         VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(date) DO UPDATE SET fiat_cents=excluded.fiat_cents, btc_sats=excluded.btc_sats,
           assets_cents=excluded.assets_cents, btc_brl=excluded.btc_brl, total_cents=excluded.total_cents",
        params![s.date, s.fiat_cents, s.btc_sats, s.assets_cents, s.btc_brl, s.total_cents],
    )?;
    Ok(())
}

pub fn snapshots(conn: &Connection) -> Result<Vec<SnapshotRow>> {
    let mut stmt = conn.prepare(
        "SELECT date, fiat_cents, btc_sats, assets_cents, btc_brl, total_cents
         FROM wealth_snapshots ORDER BY date",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(SnapshotRow {
            date: r.get(0)?,
            fiat_cents: r.get(1)?,
            btc_sats: r.get(2)?,
            assets_cents: r.get(3)?,
            btc_brl: r.get(4)?,
            total_cents: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn excluded_categories(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM excluded_categories ORDER BY name")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Alterna uma categoria na lista de excluídas dos analytics. Devolve true se adicionou.
pub fn toggle_excluded_category(conn: &Connection, name: &str) -> Result<bool> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM excluded_categories WHERE name = ?1 COLLATE NOCASE",
        [name],
        |r| r.get(0),
    )?;
    if exists > 0 {
        conn.execute(
            "DELETE FROM excluded_categories WHERE name = ?1 COLLATE NOCASE",
            [name],
        )?;
        Ok(false)
    } else {
        conn.execute("INSERT INTO excluded_categories(name) VALUES (?1)", [name])?;
        Ok(true)
    }
}
