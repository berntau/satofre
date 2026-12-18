//! Dados de mercado online (mesmo modelo do Valt): provedores com fallback,
//! job em segundo plano e cache local no banco.
//!
//! - preço ao vivo do BTC: Coinbase (spot BRL/USD) → CoinGecko
//! - histórico diário BTC/BRL: Binance (klines 1d, desde 2020) → CoinGecko (365d)
//! - câmbio USD→BRL: Frankfurter (BCE) → currency-api (jsDelivr) → BTC/BRL ÷ BTC/USD
//! - indicadores: Mayer Multiple e Rainbow (charts.bitcoin.com), Medo & Ganância
//!   (alternative.me), Dominância BTC (CoinGecko /global)
//!
//! A busca (`fetch`) é só rede, sem tocar no banco, para rodar numa thread;
//! `store` grava o resultado. Nenhum dado pessoal é enviado: só GETs públicos.

use anyhow::{anyhow, Result};
use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::time::Duration;

/// Intervalo do job automático na TUI.
pub const AUTO_INTERVAL_SECS: u64 = 15 * 60;
/// A partir de quanto tempo um dado em cache é exibido como desatualizado.
pub const STALE_HOURS: i64 = 24;

#[derive(Debug, Clone)]
pub struct Quote {
    pub key: &'static str,
    pub value: f64,
    pub label: String,
    pub extra: String,
    pub source: &'static str,
}

#[derive(Debug, Default)]
pub struct MarketData {
    /// fechamentos diários (AAAA-MM-DD, BTC em BRL)
    pub history: Vec<(String, f64)>,
    pub history_source: &'static str,
    pub live_brl: Option<f64>,
    pub live_usd: Option<f64>,
    pub live_source: &'static str,
    pub usd_brl: Option<f64>,
    pub fx_source: &'static str,
    pub quotes: Vec<Quote>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CacheRow {
    pub value: f64,
    pub label: String,
    pub extra: String,
    pub source: String,
    pub fetched_at: String,
}

impl CacheRow {
    pub fn age_hours(&self) -> Option<i64> {
        let t = DateTime::parse_from_rfc3339(&self.fetched_at).ok()?;
        Some((Utc::now() - t.with_timezone(&Utc)).num_hours())
    }
    pub fn is_stale(&self) -> bool {
        self.age_hours().map(|h| h >= STALE_HOURS).unwrap_or(true)
    }
}

// ------------------------------------------------------------------ rede

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("satofre/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn get_json(agent: &ureq::Agent, url: &str) -> Result<Value> {
    let body = agent
        .get(url)
        .call()
        .map_err(|e| anyhow!("{}: {e}", host(url)))?
        .into_string()?;
    serde_json::from_str(&body).map_err(|e| anyhow!("{}: resposta inválida ({e})", host(url)))
}

fn host(url: &str) -> &str {
    url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or(url)
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn ms_to_date(ms: i64) -> Option<String> {
    Utc.timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
}

// --------------------------------------------------------------- provedores

fn live_coinbase(a: &ureq::Agent) -> Result<(f64, f64)> {
    let brl = get_json(a, "https://api.coinbase.com/v2/prices/BTC-BRL/spot")?;
    let usd = get_json(a, "https://api.coinbase.com/v2/prices/BTC-USD/spot")?;
    let b = num(&brl["data"]["amount"]).ok_or_else(|| anyhow!("coinbase: sem BTC-BRL"))?;
    let u = num(&usd["data"]["amount"]).ok_or_else(|| anyhow!("coinbase: sem BTC-USD"))?;
    Ok((b, u))
}

fn live_coingecko(a: &ureq::Agent) -> Result<(f64, f64)> {
    let v = get_json(
        a,
        "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=brl,usd",
    )?;
    let b = num(&v["bitcoin"]["brl"]).ok_or_else(|| anyhow!("coingecko: sem brl"))?;
    let u = num(&v["bitcoin"]["usd"]).ok_or_else(|| anyhow!("coingecko: sem usd"))?;
    Ok((b, u))
}

/// Klines diários BTCBRL da Binance a partir de `since` (inclusive), paginando de 1000 em 1000.
fn history_binance(a: &ureq::Agent, since: NaiveDate) -> Result<Vec<(String, f64)>> {
    let mut start = since
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp_millis();
    let mut out = Vec::new();
    for _ in 0..10 {
        let url = format!(
            "https://api.binance.com/api/v3/klines?symbol=BTCBRL&interval=1d&limit=1000&startTime={start}"
        );
        let v = get_json(a, &url)?;
        let arr = v.as_array().ok_or_else(|| anyhow!("binance: resposta inesperada"))?;
        if arr.is_empty() {
            break;
        }
        let mut last_open = start;
        for k in arr {
            let open = k[0].as_i64().unwrap_or(0);
            if let (Some(d), Some(close)) = (ms_to_date(open), num(&k[4])) {
                if close > 0.0 {
                    out.push((d, close));
                }
            }
            last_open = open;
        }
        if arr.len() < 1000 {
            break;
        }
        start = last_open + 86_400_000;
    }
    if out.is_empty() {
        return Err(anyhow!("binance: histórico vazio"));
    }
    Ok(out)
}

fn history_coingecko(a: &ureq::Agent) -> Result<Vec<(String, f64)>> {
    let v = get_json(
        a,
        "https://api.coingecko.com/api/v3/coins/bitcoin/market_chart?vs_currency=brl&days=365&interval=daily",
    )?;
    let arr = v["prices"]
        .as_array()
        .ok_or_else(|| anyhow!("coingecko: sem preços"))?;
    let mut out: Vec<(String, f64)> = arr
        .iter()
        .filter_map(|p| Some((ms_to_date(p[0].as_i64()?)?, num(&p[1])?)))
        .collect();
    out.dedup_by(|b, a| a.0 == b.0);
    Ok(out)
}

fn fx_frankfurter(a: &ureq::Agent) -> Result<f64> {
    let v = get_json(a, "https://api.frankfurter.dev/v1/latest?base=USD&symbols=BRL")?;
    num(&v["rates"]["BRL"]).ok_or_else(|| anyhow!("frankfurter: sem BRL"))
}

fn fx_currency_api(a: &ureq::Agent) -> Result<f64> {
    let v = get_json(
        a,
        "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.json",
    )?;
    num(&v["usd"]["brl"]).ok_or_else(|| anyhow!("currency-api: sem brl"))
}

fn mayer_bitcoin_com(a: &ureq::Agent) -> Result<Quote> {
    let v = get_json(a, "https://charts.bitcoin.com/api/v1/charts/mayer")?;
    let c = &v["current"];
    let m = num(&c["mayerMultiple"]).ok_or_else(|| anyhow!("bitcoin.com: sem mayer"))?;
    let dma = num(&c["dma200"]).unwrap_or(0.0);
    let price = num(&c["price"]).unwrap_or(0.0);
    Ok(Quote {
        key: "mayer",
        value: m,
        label: c["interpretation"].as_str().unwrap_or("").to_string(),
        extra: format!("{price:.0};{dma:.0}"),
        source: "charts.bitcoin.com",
    })
}

fn rainbow_bitcoin_com(a: &ureq::Agent) -> Result<Quote> {
    let v = get_json(a, "https://charts.bitcoin.com/api/v1/charts/rainbow")?;
    let names: Vec<String> = v["metadata"]["zoneNames"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let z = &v["data"]["currentZone"];
    let name = z["name"]
        .as_str()
        .ok_or_else(|| anyhow!("bitcoin.com: sem zona do rainbow"))?
        .to_string();
    // índice da faixa: 0 = Fire Sale (mais barata) … 8 = Maximum Bubble
    let idx = names
        .iter()
        .rev()
        .position(|n| *n == name)
        .map(|i| i as f64)
        .unwrap_or(-1.0);
    let lo = num(&z["lowerBound"]).unwrap_or(0.0);
    let hi = num(&z["upperBound"]).unwrap_or(0.0);
    Ok(Quote {
        key: "rainbow",
        value: idx,
        label: name,
        extra: format!("{lo:.0};{hi:.0};{}", names.len()),
        source: "charts.bitcoin.com",
    })
}

fn fear_greed(a: &ureq::Agent) -> Result<Quote> {
    let v = get_json(a, "https://api.alternative.me/fng/?limit=1&format=json")?;
    let d = &v["data"][0];
    let val = num(&d["value"]).ok_or_else(|| anyhow!("alternative.me: sem valor"))?;
    Ok(Quote {
        key: "fear_greed",
        value: val,
        label: d["value_classification"].as_str().unwrap_or("").to_string(),
        extra: String::new(),
        source: "alternative.me",
    })
}

fn dominance(a: &ureq::Agent) -> Result<Quote> {
    let v = get_json(a, "https://api.coingecko.com/api/v3/global")?;
    let p = num(&v["data"]["market_cap_percentage"]["btc"])
        .ok_or_else(|| anyhow!("coingecko: sem dominância"))?;
    Ok(Quote {
        key: "dominance",
        value: p,
        label: String::new(),
        extra: String::new(),
        source: "coingecko.com",
    })
}

// ------------------------------------------------------------------- busca

/// Busca tudo na rede (sem banco). `history_since`: primeira data a baixar;
/// `None` baixa o histórico completo.
pub fn fetch(history_since: Option<NaiveDate>) -> MarketData {
    let a = agent();
    let mut md = MarketData::default();

    match live_coinbase(&a) {
        Ok((b, u)) => {
            md.live_brl = Some(b);
            md.live_usd = Some(u);
            md.live_source = "Coinbase";
        }
        Err(e1) => match live_coingecko(&a) {
            Ok((b, u)) => {
                md.live_brl = Some(b);
                md.live_usd = Some(u);
                md.live_source = "CoinGecko";
            }
            Err(e2) => md.errors.push(format!("preço ao vivo: {e1} · {e2}")),
        },
    }

    let since = history_since.unwrap_or_else(|| NaiveDate::from_ymd_opt(2017, 1, 1).unwrap());
    match history_binance(&a, since) {
        Ok(h) => {
            md.history = h;
            md.history_source = "Binance";
        }
        Err(e1) => match history_coingecko(&a) {
            Ok(h) => {
                md.history = h;
                md.history_source = "CoinGecko";
            }
            Err(e2) => md.errors.push(format!("histórico: {e1} · {e2}")),
        },
    }

    match fx_frankfurter(&a) {
        Ok(r) => {
            md.usd_brl = Some(r);
            md.fx_source = "Frankfurter (BCE)";
        }
        Err(e1) => match fx_currency_api(&a) {
            Ok(r) => {
                md.usd_brl = Some(r);
                md.fx_source = "currency-api";
            }
            Err(e2) => {
                if let (Some(b), Some(u)) = (md.live_brl, md.live_usd) {
                    if u > 0.0 {
                        md.usd_brl = Some(b / u);
                        md.fx_source = "BTC/BRL ÷ BTC/USD";
                    }
                } else {
                    md.errors.push(format!("câmbio: {e1} · {e2}"));
                }
            }
        },
    }

    for r in [
        mayer_bitcoin_com(&a),
        rainbow_bitcoin_com(&a),
        fear_greed(&a),
        dominance(&a),
    ] {
        match r {
            Ok(q) => md.quotes.push(q),
            Err(e) => md.errors.push(e.to_string()),
        }
    }
    md
}

// ------------------------------------------------------------------ banco

pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS market_cache(
           key TEXT PRIMARY KEY,
           value REAL NOT NULL,
           label TEXT NOT NULL DEFAULT '',
           extra TEXT NOT NULL DEFAULT '',
           source TEXT NOT NULL DEFAULT '',
           fetched_at TEXT NOT NULL
         );",
    )?;
    Ok(())
}

fn put(conn: &Connection, key: &str, value: f64, label: &str, extra: &str, source: &str, at: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO market_cache(key, value, label, extra, source, fetched_at)
         VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, label=excluded.label,
           extra=excluded.extra, source=excluded.source, fetched_at=excluded.fetched_at",
        params![key, value, label, extra, source, at],
    )?;
    Ok(())
}

/// Grava o resultado da busca. Histórico: datas antigas não sobrescrevem preços
/// cadastrados à mão; o dia de hoje recebe o preço ao vivo.
pub fn store(conn: &Connection, md: &MarketData) -> Result<String> {
    let now = Utc::now().to_rfc3339();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let tx = conn.unchecked_transaction()?;
    let mut added = 0usize;
    {
        let mut ins = tx.prepare("INSERT OR IGNORE INTO prices(date, btc_brl) VALUES (?1,?2)")?;
        for (d, p) in &md.history {
            if *d < today {
                added += ins.execute(params![d, p])?;
            }
        }
    }
    let today_price = md
        .live_brl
        .or_else(|| md.history.iter().find(|(d, _)| *d == today).map(|x| x.1));
    if let Some(p) = today_price {
        tx.execute(
            "INSERT INTO prices(date, btc_brl) VALUES (?1,?2)
             ON CONFLICT(date) DO UPDATE SET btc_brl = excluded.btc_brl",
            params![today, p],
        )?;
    }
    if let Some(b) = md.live_brl {
        put(&tx, "btc_brl", b, "", "", md.live_source, &now)?;
    }
    if let Some(u) = md.live_usd {
        put(&tx, "btc_usd", u, "", "", md.live_source, &now)?;
    }
    if let Some(r) = md.usd_brl {
        tx.execute(
            "INSERT INTO fx(currency, brl) VALUES ('USD', ?1)
             ON CONFLICT(currency) DO UPDATE SET brl = excluded.brl",
            [r],
        )?;
        put(&tx, "usd_brl", r, "", "", md.fx_source, &now)?;
    }
    if !md.history.is_empty() {
        put(&tx, "history", md.history.len() as f64, "", "", md.history_source, &now)?;
    }
    for q in &md.quotes {
        put(&tx, q.key, q.value, &q.label, &q.extra, q.source, &now)?;
    }
    let status = if md.errors.is_empty() { "ok" } else { "parcial" };
    put(&tx, "last_update", md.errors.len() as f64, status, &md.errors.join(" | "), "", &now)?;
    tx.commit()?;
    crate::report::update_snapshots(conn)?;

    let mut parts = Vec::new();
    if let Some(b) = md.live_brl {
        parts.push(format!("BTC {}", crate::db::fmt_brl((b * 100.0).round() as i64)));
    }
    parts.push(format!("{added} preços novos"));
    parts.push(format!("{} indicadores", md.quotes.len()));
    if !md.errors.is_empty() {
        parts.push(format!("{} falha(s)", md.errors.len()));
    }
    Ok(parts.join(" · "))
}

/// Primeira data a buscar: dia seguinte ao último preço histórico completo
/// (re-busca 3 dias para cobrir o fechamento de ontem); sem histórico, tudo.
pub fn history_since(conn: &Connection) -> Option<NaiveDate> {
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM prices", [], |r| r.get(0))
        .unwrap_or(0);
    if n < 200 {
        return None;
    }
    let last: Option<String> = conn
        .query_row("SELECT MAX(date) FROM prices", [], |r| r.get(0))
        .ok()
        .flatten();
    last.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .map(|d| d - chrono::Duration::days(3))
}

/// Busca + grava (uso síncrono: CLI e MCP).
pub fn update(conn: &Connection) -> Result<String> {
    let md = fetch(history_since(conn));
    if md.live_brl.is_none() && md.history.is_empty() && md.quotes.is_empty() {
        return Err(anyhow!(
            "sem conexão com as fontes de mercado: {}",
            md.errors.join(" | ")
        ));
    }
    store(conn, &md)
}

pub fn get(conn: &Connection, key: &str) -> Option<CacheRow> {
    conn.query_row(
        "SELECT value, label, extra, source, fetched_at FROM market_cache WHERE key=?1",
        [key],
        |r| {
            Ok(CacheRow {
                value: r.get(0)?,
                label: r.get(1)?,
                extra: r.get(2)?,
                source: r.get(3)?,
                fetched_at: r.get(4)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

/// Todas as linhas do cache (chave, linha).
pub fn all_rows(conn: &Connection) -> Vec<(String, CacheRow)> {
    let Ok(mut st) = conn.prepare(
        "SELECT key, value, label, extra, source, fetched_at FROM market_cache ORDER BY key",
    ) else {
        return vec![];
    };
    st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            CacheRow {
                value: r.get(1)?,
                label: r.get(2)?,
                extra: r.get(3)?,
                source: r.get(4)?,
                fetched_at: r.get(5)?,
            },
        ))
    })
    .map(|it| it.filter_map(|x| x.ok()).collect())
    .unwrap_or_default()
}

/// "agora", "há 12 min", "há 3 h", "há 2 d".
pub fn ago(fetched_at: &str) -> String {
    let Ok(t) = DateTime::parse_from_rfc3339(fetched_at) else {
        return "—".into();
    };
    let s = (Utc::now() - t.with_timezone(&Utc)).num_seconds().max(0);
    if s < 60 {
        "agora".into()
    } else if s < 3600 {
        format!("há {} min", s / 60)
    } else if s < 86_400 {
        format!("há {} h", s / 3600)
    } else {
        format!("há {} d", s / 86_400)
    }
}

/// Necessário buscar de novo? (nunca buscou ou última busca mais antiga que o intervalo)
pub fn due(conn: &Connection) -> bool {
    match get(conn, "last_update").and_then(|r| {
        DateTime::parse_from_rfc3339(&r.fetched_at).ok()
    }) {
        Some(t) => (Utc::now() - t.with_timezone(&Utc)).num_seconds() >= AUTO_INTERVAL_SECS as i64,
        None => true,
    }
}
