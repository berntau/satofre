//! Formatação pt-BR (R$, sats, %, datas) com suporte ao modo privacidade.

use satofre::{db, service};

const HIDDEN: &str = "••••••";

pub fn brl(hide: bool, cents: i64) -> String {
    if hide { HIDDEN.into() } else { db::fmt_brl(cents) }
}

pub fn brl_f(hide: bool, reais: f64) -> String {
    brl(hide, (reais * 100.0).round() as i64)
}

/// Preço de mercado (não é dado pessoal: nunca oculto).
pub fn price_brl(reais: f64) -> String {
    db::fmt_brl((reais * 100.0).round() as i64)
}

pub fn usd(v: f64) -> String {
    db::fmt_brl((v * 100.0).round() as i64).replace("R$", "US$")
}

pub fn sats(hide: bool, n: i64) -> String {
    if hide { HIDDEN.into() } else { format!("{} sats", service::fmt_int(n)) }
}

pub fn int(n: i64) -> String {
    service::fmt_int(n)
}

pub fn pct(v: f64) -> String {
    format!("{v:+.1}%").replace('.', ",")
}

pub fn dec(v: f64, places: usize) -> String {
    format!("{v:.places$}").replace('.', ",")
}

/// Valor da conta (centavos ou sats) com unidade.
pub fn amount(hide: bool, kind: &str, units: i64) -> String {
    if hide {
        return HIDDEN.into();
    }
    if kind == "btc" { format!("{} sats", service::fmt_int(units)) } else { db::fmt_brl(units) }
}

/// AAAA-MM-DD → DD/MM/AAAA
pub fn date_br(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    if p.len() == 3 { format!("{}/{}/{}", p[2], p[1], p[0]) } else { iso.to_string() }
}

/// Aceita DD/MM/AAAA, DD/MM/AA ou AAAA-MM-DD e devolve AAAA-MM-DD (sem validar o resto).
pub fn date_iso(input: &str) -> String {
    let s = input.trim();
    let p: Vec<&str> = s.split('/').collect();
    if p.len() == 3 {
        let y = if p[2].len() == 2 { format!("20{}", p[2]) } else { p[2].to_string() };
        return format!("{y}-{:0>2}-{:0>2}", p[1], p[0]);
    }
    s.to_string()
}

const MONTHS: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
const MONTHS_FULL: [&str; 12] = [
    "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
    "novembro", "dezembro",
];

/// "2026-12" → "dez/26"
pub fn month_short(m: &str) -> String {
    let p: Vec<&str> = m.split('-').collect();
    if p.len() < 2 {
        return m.into();
    }
    let i: usize = p[1].parse().unwrap_or(1);
    format!("{}/{}", MONTHS[i.clamp(1, 12) - 1], &p[0][p[0].len().saturating_sub(2)..])
}

/// "2026-12" → "dezembro de 2026"
pub fn month_long(m: &str) -> String {
    let p: Vec<&str> = m.split('-').collect();
    if p.len() < 2 {
        return m.into();
    }
    let i: usize = p[1].parse().unwrap_or(1);
    format!("{} de {}", MONTHS_FULL[i.clamp(1, 12) - 1], p[0])
}

/// Eixo de gráfico: R$ 1,2k / R$ 3,4M
pub fn axis_brl(v: f64) -> String {
    let a = v.abs();
    if a >= 1_000_000.0 {
        format!("R$ {:.1}M", v / 1_000_000.0).replace('.', ",")
    } else if a >= 1_000.0 {
        format!("R$ {:.0}k", v / 1_000.0)
    } else {
        format!("R$ {v:.0}")
    }
}
