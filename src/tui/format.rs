use crate::db;

pub(crate) fn fmt_int(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

pub(crate) fn trim_float(v: f64) -> String {
    let s = format!("{:.8}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

pub(crate) fn profile_summary(lines: &[db::ProfileLine]) -> (i64, i64, f64) {
    let mut qty = 0i64;
    let mut cost = 0i64;
    for l in lines {
        match l.kind.as_str() {
            "sell" => {
                if qty > 0 {
                    let avg = cost as f64 / qty as f64;
                    let q = l.quantity.min(qty);
                    cost -= (avg * q as f64).round() as i64;
                    qty -= q;
                }
            }
            _ => {
                qty += l.quantity;
                cost += l.amount;
            }
        }
    }
    let avg_cents_per_btc = if qty > 0 { cost as f64 / qty as f64 * 1e8 } else { 0.0 };
    (qty, cost, avg_cents_per_btc)
}

