use chrono::{Datelike, Local, NaiveDate};
use rusqlite::Connection;
use crate::db;
use super::*;

pub struct IndicatorInfo {
    pub name: &'static str,
    pub value: String,
    pub zone: String,
    pub detail: String,
    pub available: bool,
    /// origem do valor: "local" (série de preços) ou o site da API
    pub source: String,
    /// "há 5 min" para dados online
    pub age: String,
    pub stale: bool,
    pub gauge: Option<Gauge>,
}

/// Tom de uma faixa da escala (a TUI escolhe a cor).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Good,
    Neutral,
    Warm,
    Bad,
}

/// Escala visual de um indicador: faixas contíguas [min, limite) com tom, e o valor atual.
#[derive(Clone, Debug)]
pub struct Gauge {
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub bands: Vec<(f64, Tone)>,
    /// escala logarítmica (Power Law usa desvio linear; Mayer fica linear)
    pub labels: (String, String),
}

impl IndicatorInfo {
    fn local(name: &'static str, value: String, zone: String, detail: String, available: bool, gauge: Option<Gauge>) -> Self {
        Self { name, value, zone, detail, available, source: "local".into(), age: String::new(), stale: false, gauge }
    }
}

fn gauge(min: f64, max: f64, value: f64, bands: &[(f64, Tone)]) -> Gauge {
    Gauge {
        min,
        max,
        value,
        bands: bands.to_vec(),
        labels: (fmt_g(min), fmt_g(max)),
    }
}

fn fmt_g(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}").replace('.', ",") }
}

/// Série diária de preços BTC/BRL (ordenada).
pub fn price_series(conn: &Connection) -> Vec<(NaiveDate, f64)> {
    let mut rows: Vec<(NaiveDate, f64)> = conn
        .prepare("SELECT date, btc_brl FROM prices ORDER BY date")
        .ok()
        .map(|mut st| {
            st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))
                .ok()
                .map(|it| {
                    it.filter_map(|r| r.ok())
                        .filter_map(|(d, p)| {
                            NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                                .ok()
                                .map(|nd| (nd, p))
                        })
                        .filter(|(_, p)| *p > 0.0)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .unwrap_or_default();
    rows.sort_by_key(|x| x.0);
    rows
}

/// Média móvel simples de `window` pontos para cada índice (None antes de completar a janela).
pub fn sma_series(rows: &[(NaiveDate, f64)], window: usize) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(rows.len());
    let mut sum = 0.0;
    for i in 0..rows.len() {
        sum += rows[i].1;
        if i >= window {
            sum -= rows[i - window].1;
        }
        out.push(if window > 0 && i + 1 >= window { Some(sum / window as f64) } else { None });
    }
    out
}

/// Variação % do último preço contra N dias antes (pela data mais próxima anterior).
pub fn price_change(rows: &[(NaiveDate, f64)], days: i64) -> Option<f64> {
    let (ld, lp) = *rows.last()?;
    let target = ld - chrono::Duration::days(days);
    let (_, p0) = rows.iter().rev().find(|(d, _)| *d <= target)?;
    if *p0 > 0.0 { Some((lp / p0 - 1.0) * 100.0) } else { None }
}

const HALVINGS: [(i32, u32, u32); 4] = [
    (2012, 11, 28),
    (2016, 7, 9),
    (2020, 5, 11),
    (2024, 4, 20),
];

fn block_subsidy(d: NaiveDate) -> f64 {
    let mut subsidy = 50.0f64;
    for (y, m, day) in HALVINGS {
        if d >= NaiveDate::from_ymd_opt(y, m, day).unwrap() {
            subsidy /= 2.0;
        }
    }
    subsidy
}

/// Indicadores macro do BTC. Os de razão saem da série diária de preços
/// (baixada automaticamente da Binance); Mayer, Rainbow, Medo & Ganância e
/// Dominância vêm do cache online (`market_cache`) quando disponível.
pub fn indicators(conn: &Connection) -> Vec<IndicatorInfo> {
    use crate::market;
    let rows = price_series(conn);
    let n = rows.len();
    let today = Local::now().date_naive();
    let latest_date = rows.last().map(|x| x.0).unwrap_or(today);
    let latest = rows.last().map(|x| x.1).unwrap_or(0.0);
    let sma = |window: usize| -> Option<f64> {
        if n < window || window == 0 {
            None
        } else {
            let sum: f64 = rows[n - window..].iter().map(|x| x.1).sum();
            Some(sum / window as f64)
        }
    };
    let online = |ind: &mut IndicatorInfo, c: &market::CacheRow| {
        ind.source = c.source.clone();
        ind.age = market::ago(&c.fetched_at);
        ind.stale = c.is_stale();
    };
    let mut out: Vec<IndicatorInfo> = Vec::new();
    use Tone::*;

    // Mayer Multiple — online (USD, charts.bitcoin.com) com fallback local (BRL)
    let mayer_bands = [(0.6, Good), (0.8, Good), (1.5, Neutral), (2.4, Warm), (4.0, Bad)];
    let mayer_zone = |m: f64| -> &'static str {
        if m < 0.6 {
            "subvalorizado extremo"
        } else if m < 0.8 {
            "oportunidade"
        } else if m < 1.5 {
            "zona neutra"
        } else if m < 2.4 {
            "elevado"
        } else {
            "sobrevalorizado"
        }
    };
    if let Some(c) = market::get(conn, "mayer") {
        let mut parts = c.extra.split(';');
        let price: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let dma: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let mut ind = IndicatorInfo::local(
            "Mayer Multiple",
            format!("{:.2}", c.value),
            mayer_zone(c.value).into(),
            format!("preço US$ {price:.0} ÷ média 200d US$ {dma:.0} · <0,8 oportunidade · >2,4 sobrevalorizado"),
            true,
            Some(gauge(0.0, 3.0, c.value, &mayer_bands)),
        );
        online(&mut ind, &c);
        out.push(ind);
    } else {
        let mayer = sma(200).map(|ma| latest / ma);
        out.push(IndicatorInfo::local(
            "Mayer Multiple",
            mayer.map(|m| format!("{m:.2}")).unwrap_or_else(|| "—".into()),
            mayer.map(mayer_zone).unwrap_or("sem dados").into(),
            if mayer.is_none() {
                format!("precisa de 200 preços diários (tem {n}) — tecle u para baixar")
            } else {
                "preço ÷ SMA(200d) em BRL · <0,8 oportunidade · >2,4 sobrevalorizado".into()
            },
            mayer.is_some(),
            mayer.map(|m| gauge(0.0, 3.0, m, &mayer_bands)),
        ));
    }

    // Rainbow Chart — online
    if let Some(c) = market::get(conn, "rainbow") {
        let mut parts = c.extra.split(';');
        let lo: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let hi: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let total: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(9.0);
        let idx = c.value;
        let tone_zone = if idx <= 2.0 {
            "fundo / compra"
        } else if idx <= 4.0 {
            "barato / HODL"
        } else if idx <= 6.0 {
            "aquecido"
        } else {
            "bolha / topo"
        };
        let name_pt = match c.label.as_str() {
            "Fire Sale" => "Liquidação",
            "BUY!" => "COMPRE!",
            "Accumulate" => "Acumular",
            "Still Cheap" => "Ainda barato",
            "HODL!" => "HODL!",
            "Is This A Bubble?" => "É bolha?",
            "FOMO Intensifies" => "FOMO subindo",
            "Sell. Seriously, SELL!" => "VENDA!",
            "Maximum Bubble Territory" => "Bolha máxima",
            other => other,
        };
        let mut ind = IndicatorInfo::local(
            "Rainbow Chart",
            name_pt.to_string(),
            tone_zone.into(),
            format!(
                "\"{}\" — faixa {} de {:.0} (1 = mais barata) · preço dentro da faixa: US$ {lo:.0} – US$ {hi:.0}",
                c.label,
                idx as i64 + 1,
                total
            ),
            idx >= 0.0,
            Some(Gauge {
                min: 0.0,
                max: total.max(1.0),
                value: idx + 0.5,
                bands: vec![(3.0, Good), (5.0, Neutral), (7.0, Warm), (total.max(8.0), Bad)],
                labels: ("Fire Sale".into(), "Bolha".into()),
            }),
        );
        online(&mut ind, &c);
        out.push(ind);
    } else {
        out.push(offline_row("Rainbow Chart", "charts.bitcoin.com"));
    }

    // Medo & Ganância — online
    if let Some(c) = market::get(conn, "fear_greed") {
        let pt = match c.label.as_str() {
            "Extreme Fear" => "medo extremo",
            "Fear" => "medo",
            "Neutral" => "neutro",
            "Greed" => "ganância",
            "Extreme Greed" => "ganância extrema",
            _ => "—",
        };
        let mut ind = IndicatorInfo::local(
            "Medo & Ganância",
            format!("{:.0}", c.value),
            pt.into(),
            "0–24 medo extremo (historicamente bom p/ comprar) · 75–100 ganância extrema".into(),
            true,
            Some(gauge(0.0, 100.0, c.value, &[(25.0, Good), (46.0, Good), (55.0, Neutral), (75.0, Warm), (100.0, Bad)])),
        );
        online(&mut ind, &c);
        out.push(ind);
    } else {
        out.push(offline_row("Medo & Ganância", "alternative.me"));
    }

    // Dominância — online
    if let Some(c) = market::get(conn, "dominance") {
        let zone = if c.value >= 60.0 {
            "BTC dominante"
        } else if c.value >= 45.0 {
            "equilibrado"
        } else {
            "altseason"
        };
        let mut ind = IndicatorInfo::local(
            "Dominância BTC",
            format!("{:.1}%", c.value),
            zone.into(),
            "fatia do BTC no valor total do mercado cripto".into(),
            true,
            Some(gauge(30.0, 75.0, c.value, &[(45.0, Neutral), (60.0, Neutral), (75.0, Neutral)])),
        );
        online(&mut ind, &c);
        out.push(ind);
    } else {
        out.push(offline_row("Dominância BTC", "coingecko.com"));
    }

    // 200W MA Multiple
    let ma200w = sma(1400).map(|ma| latest / ma);
    out.push(IndicatorInfo::local(
        "200W MA Multiple",
        ma200w.map(|m| format!("{m:.2}x")).unwrap_or_else(|| "—".into()),
        match ma200w {
            Some(m) if m <= 1.1 => "zona de acumulação",
            Some(m) if m <= 2.5 => "meio de ciclo",
            Some(_) => "estendido",
            None => "sem dados",
        }
        .into(),
        if ma200w.is_none() {
            format!("precisa de 1400 preços diários (tem {n})")
        } else {
            "preço ÷ média de 200 semanas · ≤1,1x acumulação · >2,5x estendido".into()
        },
        ma200w.is_some(),
        ma200w.map(|m| gauge(0.0, 4.0, m, &[(1.1, Good), (2.5, Neutral), (4.0, Bad)])),
    ));

    // RSI mensal 14M (Wilder)
    let mut monthly: Vec<f64> = Vec::new();
    let mut last_key: i32 = -1;
    for (d, p) in &rows {
        let key = d.year() * 12 + d.month0() as i32;
        if key == last_key {
            if let Some(last) = monthly.last_mut() {
                *last = *p;
            }
        } else {
            monthly.push(*p);
            last_key = key;
        }
    }
    let rsi_val = rsi_wilder(&monthly, 14);
    out.push(IndicatorInfo::local(
        "RSI mensal (14M)",
        rsi_val.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()),
        match rsi_val {
            Some(v) if v <= 45.0 => "sobrevendido",
            Some(v) if v >= 75.0 => "sobrecomprado",
            Some(_) => "neutro",
            None => "sem dados",
        }
        .into(),
        if rsi_val.is_none() {
            format!("precisa de 15 meses de fechamentos (tem {})", monthly.len())
        } else {
            "RSI de Wilder sobre fechamentos mensais · ≤45 sobrevendido · ≥75 sobrecomprado".into()
        },
        rsi_val.is_some(),
        rsi_val.map(|v| gauge(0.0, 100.0, v, &[(45.0, Good), (75.0, Neutral), (100.0, Bad)])),
    ));

    // Pi Cycle Top
    let pi: Option<(f64, f64, f64)> = match (sma(111), sma(350)) {
        (Some(ma111), Some(ma350)) if ma350 > 0.0 => {
            let dbl = ma350 * 2.0;
            Some((ma111 / dbl, ma111, dbl))
        }
        _ => None,
    };
    out.push(IndicatorInfo::local(
        "Pi Cycle Top",
        pi.map(|(r, _, _)| format!("{r:.2}")).unwrap_or_else(|| "—".into()),
        match pi {
            Some((r, _, _)) if r >= 1.0 => "sinal de topo de ciclo",
            Some((r, _, _)) if r >= 0.7 => "aquecendo",
            Some(_) => "longe do topo",
            None => "sem dados",
        }
        .into(),
        match pi {
            Some((_, a, b)) => format!(
                "SMA(111d) {} ÷ 2×SMA(350d) {} · ≥1,00 sinal de topo",
                db::fmt_brl((a * 100.0).round() as i64),
                db::fmt_brl((b * 100.0).round() as i64)
            ),
            None => format!("precisa de 350 preços diários (tem {n})"),
        },
        pi.is_some(),
        pi.map(|(r, _, _)| gauge(0.0, 1.2, r, &[(0.7, Good), (0.9, Neutral), (1.0, Warm), (1.2, Bad)])),
    ));

    // Power Law (USD)
    let genesis = NaiveDate::from_ymd_opt(2009, 1, 3).unwrap();
    let days_since_genesis = (latest_date - genesis).num_days();
    let fx_usd = fx_rate(conn, "USD");
    let power: Option<(f64, f64)> = if days_since_genesis > 0 && latest > 0.0 {
        fx_usd.filter(|r| *r > 0.0).map(|fx| {
            let log_fair = -17.01593313 + 5.84509376 * (days_since_genesis as f64).log10();
            let fair_usd = 10f64.powf(log_fair);
            let price_usd = latest / fx;
            ((price_usd - fair_usd) / fair_usd * 100.0, fair_usd)
        })
    } else {
        None
    };
    out.push(IndicatorInfo::local(
        "Power Law",
        power.map(|(d, _)| format!("{d:+.1}%")).unwrap_or_else(|| "—".into()),
        match power {
            Some((d, _)) if d <= -20.0 => "subvalorizado",
            Some((d, _)) if d <= 50.0 => "corredor justo",
            Some(_) => "aquecido",
            None => "sem dados",
        }
        .into(),
        if let Some((_, fair)) = power {
            format!("desvio do valor justo da Power Law (US$ {fair:.0}) · ≤−20% subvalorizado · >+50% aquecido")
        } else if fx_usd.is_none() {
            "precisa do câmbio USD (baixado automaticamente; tecle u)".into()
        } else {
            "sem série de preços".into()
        },
        power.is_some(),
        power.map(|(d, _)| gauge(-90.0, 150.0, d, &[(-20.0, Good), (50.0, Neutral), (150.0, Bad)])),
    ));

    // BTC ATH Drawdown
    let mut ath_price = 0.0f64;
    let mut ath_date = latest_date;
    for (d, p) in &rows {
        if *p >= ath_price {
            ath_price = *p;
            ath_date = *d;
        }
    }
    let ath_dd: Option<(f64, i64)> = if ath_price > 0.0 {
        let dd = (latest - ath_price) / ath_price * 100.0;
        let days = (latest_date - ath_date).num_days().max(0);
        Some((dd, days))
    } else {
        None
    };
    out.push(IndicatorInfo::local(
        "BTC ATH Drawdown",
        ath_dd
            .map(|(dd, days)| format!("{dd:.1}% ({days}d)"))
            .unwrap_or_else(|| "—".into()),
        match ath_dd {
            Some((dd, _)) if dd <= -50.0 => "drawdown profundo",
            Some((dd, _)) if dd <= -20.0 => "correção",
            Some(_) => "perto do topo",
            None => "sem dados",
        }
        .into(),
        if ath_price > 0.0 {
            format!(
                "topo do BTC em R$: {} em {}",
                db::fmt_brl((ath_price * 100.0).round() as i64),
                ath_date.format("%d/%m/%Y")
            )
        } else {
            "sem série de preços do BTC".into()
        },
        ath_dd.is_some(),
        ath_dd.map(|(dd, _)| Gauge {
            min: -80.0,
            max: 0.0,
            value: dd,
            bands: vec![(-50.0, Good), (-20.0, Neutral), (0.0, Warm)],
            labels: ("-80%".into(), "ATH".into()),
        }),
    ));

    // Puell Multiple
    let puell: Option<f64> = if n >= 365 {
        let issuance: Vec<f64> = rows
            .iter()
            .map(|(d, p)| block_subsidy(*d) * 144.0 * *p)
            .collect();
        let last_i = issuance[n - 1];
        let avg: f64 = issuance[n - 365..].iter().sum::<f64>() / 365.0;
        if avg > 0.0 { Some(last_i / avg) } else { None }
    } else {
        None
    };
    out.push(IndicatorInfo::local(
        "Puell Multiple",
        puell.map(|m| format!("{m:.2}")).unwrap_or_else(|| "—".into()),
        match puell {
            Some(m) if m <= 0.5 => "subvalorizado",
            Some(m) if m <= 2.5 => "normal",
            Some(_) => "aquecido",
            None => "sem dados",
        }
        .into(),
        if puell.is_none() {
            format!("precisa de 365 preços diários (tem {n})")
        } else {
            "emissão diária (subsídio × 144 blocos × preço) ÷ média de 365d".into()
        },
        puell.is_some(),
        puell.map(|m| gauge(0.0, 4.0, m, &[(0.5, Good), (2.5, Neutral), (4.0, Bad)])),
    ));

    out
}

fn offline_row(name: &'static str, src: &str) -> IndicatorInfo {
    IndicatorInfo {
        name,
        value: "—".into(),
        zone: "sem dados online".into(),
        detail: format!("buscado em {src} — tecle u (ou satofre market) para atualizar"),
        available: false,
        source: src.into(),
        age: String::new(),
        stale: true,
        gauge: None,
    }
}

fn rsi_wilder(closes: &[f64], period: usize) -> Option<f64> {
    if closes.len() < period + 1 {
        return None;
    }
    let (mut g, mut l) = (0.0f64, 0.0f64);
    for i in 1..=period {
        let d = closes[i] - closes[i - 1];
        if d > 0.0 { g += d } else { l -= d }
    }
    let p = period as f64;
    let (mut ag, mut al) = (g / p, l / p);
    for i in period + 1..closes.len() {
        let d = closes[i] - closes[i - 1];
        ag = (ag * (p - 1.0) + d.max(0.0)) / p;
        al = (al * (p - 1.0) + (-d).max(0.0)) / p;
    }
    Some(if al == 0.0 {
        if ag == 0.0 { 50.0 } else { 100.0 }
    } else {
        100.0 - 100.0 / (1.0 + ag / al)
    })
}
