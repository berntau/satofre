use anyhow::{anyhow, bail, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::Aead;
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params_from_iter, Connection};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAGIC: &[u8; 8] = b"SATOFRE1";
const VERSION: u8 = 1;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;

const TABLES: &[(&str, &[&str])] = &[
    ("accounts", &["id", "name", "kind", "currency", "initial"]),
    ("categories", &["id", "name"]),
    (
        "transactions",
        &[
            "id",
            "date",
            "description",
            "category_id",
            "account_id",
            "amount",
            "excluded",
            "notes",
            "pair_id",
            "fixed_expense_id",
            "fixed_ref",
            "asset_id",
        ],
    ),
    ("prices", &["date", "btc_brl"]),
    ("fx", &["currency", "brl"]),
    (
        "assets",
        &[
            "id",
            "name",
            "kind",
            "quantity",
            "price",
            "currency",
            "dividend_per_share",
            "dividend_account_id",
            "dividend_since",
            "dividend_last",
        ],
    ),
    (
        "fixed_expenses",
        &["id", "name", "amount_cents", "day", "account_id", "category_id", "enabled"],
    ),
    (
        "wealth_snapshots",
        &["date", "fiat_cents", "btc_sats", "assets_cents", "btc_brl", "total_cents"],
    ),
    ("excluded_categories", &["name"]),
    (
        "market_cache",
        &["key", "value", "label", "extra", "source", "fetched_at"],
    ),
    ("profiles", &["id", "name", "visible"]),
    (
        "profile_lines",
        &["id", "profile_id", "kind", "date", "quantity", "amount", "comment"],
    ),
];

fn derive_key(password: &str, salt: &[u8]) -> Result<[u8; 32]> {
    // Argon2id: 19 MiB, 2 iterações, 1 thread (mínimo recomendado OWASP)
    let params = Params::new(19 * 1024, 2, 1, None).map_err(|e| anyhow!("params argon2: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    argon
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow!("falha ao derivar chave: {e}"))?;
    Ok(key)
}

fn table_to_json(conn: &Connection, table: &str, cols: &[&str]) -> Result<Value> {
    let sql = format!("SELECT {} FROM {} ORDER BY 1", cols.join(","), table);
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let mut obj = Map::new();
        for (i, col) in cols.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => json!(x),
                ValueRef::Real(f) => json!(f),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                ValueRef::Blob(_) => Value::Null,
            };
            obj.insert((*col).to_string(), v);
        }
        out.push(Value::Object(obj));
    }
    Ok(Value::Array(out))
}

fn jval(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else {
                SqlValue::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        _ => SqlValue::Null,
    }
}

/// Cria um backup criptografado (Argon2id + XChaCha20-Poly1305) de todo o banco.
pub fn backup(conn: &Connection, file: &str, password: &str) -> Result<usize> {
    let mut tables = Map::new();
    for (table, cols) in TABLES {
        tables.insert((*table).to_string(), table_to_json(conn, table, cols)?);
    }
    let exported_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let payload = json!({
        "format": "satofre-backup",
        "version": VERSION,
        "exported_at": exported_at,
        "tables": tables,
    });
    let plain = serde_json::to_vec(&payload)?;

    let mut salt = [0u8; SALT_LEN];
    getrandom::getrandom(&mut salt).map_err(|e| anyhow!("rng: {e}"))?;
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::getrandom(&mut nonce).map_err(|e| anyhow!("rng: {e}"))?;

    let key = derive_key(password, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce), plain.as_slice())
        .map_err(|e| anyhow!("falha ao criptografar: {e}"))?;

    let mut out = Vec::with_capacity(8 + 1 + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    fs::write(file, &out)?;
    Ok(TABLES.len())
}

pub fn has_data(conn: &Connection) -> Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT (SELECT COUNT(*) FROM accounts) + (SELECT COUNT(*) FROM transactions)
              + (SELECT COUNT(*) FROM prices) + (SELECT COUNT(*) FROM assets)
              + (SELECT COUNT(*) FROM fixed_expenses) + (SELECT COUNT(*) FROM profiles)",
        [],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// Restaura um backup criptografado, substituindo os dados do banco atual.
pub fn restore(conn: &Connection, file: &str, password: &str) -> Result<String> {
    if !Path::new(file).exists() {
        bail!("arquivo não encontrado: {file}");
    }
    let raw = fs::read(file)?;
    if raw.len() < 8 + 1 + SALT_LEN + NONCE_LEN {
        bail!("arquivo inválido ou truncado");
    }
    if &raw[..8] != MAGIC {
        bail!("não é um backup do satofre (assinatura inválida)");
    }
    if raw[8] != VERSION {
        bail!("versão de backup não suportada: {}", raw[8]);
    }
    let salt = &raw[9..9 + SALT_LEN];
    let nonce = &raw[9 + SALT_LEN..9 + SALT_LEN + NONCE_LEN];
    let ciphertext = &raw[9 + SALT_LEN + NONCE_LEN..];

    let key = derive_key(password, salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let plain = cipher
        .decrypt(XNonce::from_slice(nonce), ciphertext)
        .map_err(|_| anyhow!("senha incorreta ou backup corrompido"))?;
    let payload: Value = serde_json::from_slice(&plain)?;
    let tables = payload
        .get("tables")
        .and_then(|t| t.as_object())
        .ok_or_else(|| anyhow!("estrutura do backup inválida"))?;

    let tx = conn.unchecked_transaction()?;
    // apaga filhos primeiro, depois pais
    for (table, _) in TABLES.iter().rev() {
        tx.execute(&format!("DELETE FROM {table}"), [])?;
    }
    let mut summary = Vec::new();
    for (table, cols) in TABLES {
        let arr = tables
            .get(*table)
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let ph = (1..=cols.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("INSERT INTO {table} ({}) VALUES ({ph})", cols.join(","));
        let mut stmt = tx.prepare(&sql)?;
        for row in &arr {
            let obj = row.as_object().ok_or_else(|| anyhow!("linha inválida em {table}"))?;
            let vals: Vec<SqlValue> = cols
                .iter()
                .map(|c| obj.get(*c).map(jval).unwrap_or(SqlValue::Null))
                .collect();
            stmt.execute(params_from_iter(vals.iter()))?;
        }
        summary.push(format!("{table}={}", arr.len()));
    }
    tx.commit()?;
    Ok(summary.join(" "))
}
