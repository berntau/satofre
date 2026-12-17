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

/// Indicadores macro do BTC: calculados localmente quando há histórico diário
/// de preços suficiente; os que dependem de dados externos aparecem como sem dados.
pub fn indicators(conn: &Connection) -> Vec<IndicatorInfo> {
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
    let mut out: Vec<IndicatorInfo> = Vec::new();

    // Mayer Multiple
    let mayer = sma(200).map(|ma| latest / ma);
    out.push(IndicatorInfo {
        name: "Mayer Multiple",
        value: mayer
            .map(|m| format!("{m:.2}"))
            .unwrap_or_else(|| "—".into()),
        zone: match mayer {
            Some(m) if m > 2.4 => "sobrevalorizado",
            Some(m) if m < 0.8 => "oportunidade",
            Some(_) => "zona neutra",
            None => "sem dados",
        }
        .into(),
        detail: if mayer.is_none() {
            format!("precisa de 200 preços diários (tem {n})")
        } else {
            "preço ÷ SMA(200d) · >2,4 sobrevalorizado · <0,8 oportunidade".into()
        },
        available: mayer.is_some(),
    });

    // 200W MA Multiple
    let ma200w = sma(1400).map(|ma| latest / ma);
    out.push(IndicatorInfo {
        name: "200W MA Multiple",
        value: ma200w
            .map(|m| format!("{m:.2}x"))
            .unwrap_or_else(|| "—".into()),
        zone: match ma200w {
            Some(m) if m <= 1.1 => "zona de acumulação",
            Some(m) if m <= 2.5 => "meio de ciclo",
            Some(_) => "estendido",
            None => "sem dados",
        }
        .into(),
        detail: if ma200w.is_none() {
            format!("precisa de 1400 preços diários (tem {n})")
        } else {
            "preço ÷ SMA(1400d = 200 semanas) · ≤1,1x acumulação · >2,5x estendido".into()
        },
        available: ma200w.is_some(),
    });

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
    let rsi_val: Option<f64> = if monthly.len() >= 15 {
        let mut sum_gain = 0.0f64;
        let mut sum_loss = 0.0f64;
        for i in 1..=14 {
            let delta = monthly[i] - monthly[i - 1];
            if delta > 0.0 {
                sum_gain += delta;
            } else {
                sum_loss += -delta;
            }
        }
        let mut avg_gain = sum_gain / 14.0;
        let mut avg_loss = sum_loss / 14.0;
        for i in 15..monthly.len() {
            let delta = monthly[i] - monthly[i - 1];
            let gain = if delta > 0.0 { delta } else { 0.0 };
            let loss = if delta < 0.0 { -delta } else { 0.0 };
            avg_gain = (avg_gain * 13.0 + gain) / 14.0;
            avg_loss = (avg_loss * 13.0 + loss) / 14.0;
        }
        let rsi = if avg_loss == 0.0 {
            if avg_gain == 0.0 {
                50.0
            } else {
                100.0
            }
        } else {
            let rs = avg_gain / avg_loss;
            100.0 - 100.0 / (1.0 + rs)
        };
        Some(rsi)
    } else {
        None
    };
    out.push(IndicatorInfo {
        name: "RSI mensal (14M)",
        value: rsi_val
            .map(|v| format!("{v:.1}"))
            .unwrap_or_else(|| "—".into()),
        zone: match rsi_val {
            Some(v) if v <= 45.0 => "sobrevendido",
            Some(v) if v >= 75.0 => "sobrecomprado",
            Some(_) => "neutro",
            None => "sem dados",
        }
        .into(),
        detail: if rsi_val.is_none() {
            format!("precisa de 15 meses de fechamentos (tem {})", monthly.len())
        } else {
            "RSI de Wilder sobre fechamentos mensais · ≤45 sobrevendido · ≥75 sobrecomprado".into()
        },
        available: rsi_val.is_some(),
    });

    // Pi Cycle Top
    let pi: Option<(f64, f64, f64)> = match (sma(111), sma(350)) {
        (Some(ma111), Some(ma350)) if ma350 > 0.0 => {
            let dbl = ma350 * 2.0;
            Some((ma111 / dbl, ma111, dbl))
        }
        _ => None,
    };
    out.push(IndicatorInfo {
        name: "Pi Cycle Top",
        value: pi
            .map(|(r, _, _)| format!("{r:.2}"))
            .unwrap_or_else(|| "—".into()),
        zone: match pi {
            Some((r, _, _)) if r >= 1.0 => "sinal de topo de ciclo",
            Some((r, _, _)) if r >= 0.7 => "aquecendo",
            Some(_) => "longe do topo",
            None => "sem dados",
        }
        .into(),
        detail: match pi {
            Some((_, a, b)) => format!(
                "SMA(111d) {} ÷ 2×SMA(350d) {} · ≥1,00 sinal de topo",
                db::fmt_brl((a * 100.0).round() as i64),
                db::fmt_brl((b * 100.0).round() as i64)
            ),
            None => format!("precisa de 350 preços diários (tem {n})"),
        },
        available: pi.is_some(),
    });

    // Power Law
    let genesis = NaiveDate::from_ymd_opt(2009, 1, 3).unwrap();
    let days_since_genesis = (latest_date - genesis).num_days();
    let fx_usd = fx_rate(conn, "USD");
    let power: Option<(f64, f64)> = if days_since_genesis > 0 {
        fx_usd.filter(|r| *r > 0.0).map(|fx| {
            let log_fair = -17.01593313 + 5.84509376 * (days_since_genesis as f64).log10();
            let fair_usd = 10f64.powf(log_fair);
            let price_usd = latest / fx;
            let dev = (price_usd - fair_usd) / fair_usd * 100.0;
            (power_dev_to_value(dev), fair_usd)
        })
    } else {
        None
    };
    out.push(IndicatorInfo {
        name: "Power Law",
        value: power
            .map(|(d, _)| format!("{d:+.1}%"))
            .unwrap_or_else(|| "—".into()),
        zone: match power {
            Some((d, _)) if d <= -20.0 => "subvalorizado",
            Some((d, _)) if d <= 50.0 => "corredor justo",
            Some(_) => "aquecido",
            None => "sem dados",
        }
        .into(),
        detail: if let Some((_, fair)) = power {
            format!(
                "desvio do fair value Power Law: US$ {:.0} · ≤−20% subvalorizado · >+50% aquecido",
                fair
            )
        } else if fx_usd.is_none() {
            "precisa de câmbio USD cadastrado (satofre fx USD <taxa>)".into()
        } else {
            "sem data válida na série de preços".into()
        },
        available: power.is_some(),
    });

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
    out.push(IndicatorInfo {
        name: "BTC ATH Drawdown",
        value: ath_dd
            .map(|(dd, days)| format!("{dd:.1}% ({days}d)"))
            .unwrap_or_else(|| "—".into()),
        zone: match ath_dd {
            Some((dd, _)) if dd <= -50.0 => "drawdown profundo",
            Some((dd, _)) if dd <= -20.0 => "correção",
            Some(_) => "perto do topo",
            None => "sem dados",
        }
        .into(),
        detail: if ath_price > 0.0 {
            format!(
                "ATH do preço do BTC: {} em {} · queda desde o topo e dias desde o ATH",
                db::fmt_brl((ath_price * 100.0).round() as i64),
                ath_date
            )
        } else {
            "sem série de preços do BTC".into()
        },
        available: ath_dd.is_some(),
    });

    // Puell Multiple
    let puell: Option<f64> = if n >= 365 {
        let issuance: Vec<f64> = rows
            .iter()
            .map(|(d, p)| block_subsidy(*d) * 144.0 * *p)
            .collect();
        let last_i = issuance[n - 1];
        let avg: f64 = issuance[n - 365..].iter().sum::<f64>() / 365.0;
        if avg > 0.0 {
            Some(last_i / avg)
        } else {
            None
        }
    } else {
        None
    };
    out.push(IndicatorInfo {
        name: "Puell Multiple",
        value: puell
            .map(|m| format!("{m:.2}"))
            .unwrap_or_else(|| "—".into()),
        zone: match puell {
            Some(m) if m <= 0.5 => "subvalorizado",
            Some(m) if m <= 2.5 => "normal",
            Some(_) => "aquecido",
            None => "sem dados",
        }
        .into(),
        detail: if puell.is_none() {
            format!("precisa de 365 preços diários (tem {n})")
        } else {
            "emissão diária (subsídio de bloco × 144 × preço) ÷ média de 365d".into()
        },
        available: puell.is_some(),
    });

    // Externos (requerem fetch online opt-in — fase R11)
    out.push(IndicatorInfo {
        name: "Rainbow Chart",
        value: "—".into(),
        zone: "requer busca online".into(),
        detail: "zona do Rainbow Chart (charts.bitcoin.com) — busca online opt-in ainda não configurada".into(),
        available: false,
    });
    out.push(IndicatorInfo {
        name: "Medo & Ganância",
        value: "—".into(),
        zone: "requer busca online".into(),
        detail: "Fear & Greed (alternative.me) — busca online opt-in ainda não configurada".into(),
        available: false,
    });
    out.push(IndicatorInfo {
        name: "Dominância BTC",
        value: "—".into(),
        zone: "requer busca online".into(),
        detail: "dominância de mercado (CoinGecko) — busca online opt-in ainda não configurada".into(),
        available: false,
    });

    out
}

fn power_dev_to_value(dev: f64) -> f64 {
    dev
}
