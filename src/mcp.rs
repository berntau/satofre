use anyhow::{anyhow, Result};
use std::io::Read;
use chrono::Local;
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::db;
use crate::report;

const PROTOCOL: &str = "2025-06-18";

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub fn bind(port: u16) -> Result<tiny_http::Server> {
    let addr = format!("127.0.0.1:{port}");
    tiny_http::Server::http(&addr).map_err(|e| anyhow!("não consegui abrir {addr}: {e}"))
}

pub fn serve(conn: &Connection, port: u16) -> Result<()> {
    let server = bind(port)?;
    println!("satofre MCP ouvindo em http://127.0.0.1:{port}/mcp  (Ctrl+C para encerrar)");
    for request in server.incoming_requests() {
        handle_request(conn, request);
    }
    Ok(())
}

/// Inicia o servidor numa thread (usado pelo liga/desliga dentro da TUI).
pub fn spawn(
    server: tiny_http::Server,
    db_path: String,
    password: Option<String>,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let conn = match db::open(&db_path, password.as_deref()) {
            Ok(c) => c,
            Err(_) => return,
        };
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            match server.recv_timeout(Duration::from_millis(150)) {
                Ok(Some(request)) => handle_request(&conn, request),
                Ok(None) => {}
                Err(_) => break,
            }
        }
    })
}

fn handle_request(conn: &Connection, mut request: tiny_http::Request) {
    let method = request.method().as_str().to_uppercase();
    let path = request.url().split('?').next().unwrap_or("").to_string();
    if method == "POST" && path == "/mcp" {
        let mut body = String::new();
        let _ = request.as_reader().read_to_string(&mut body);
        match handle_message(conn, &body) {
            Some((code, text)) => {
                let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();
                let resp = tiny_http::Response::from_string(text).with_status_code(code).with_header(header);
                let _ = request.respond(resp);
            }
            None => {
                let _ = request.respond(tiny_http::Response::empty(202));
            }
        }
    } else if method == "GET" && path == "/mcp" {
        let _ = request.respond(tiny_http::Response::from_string("satofre MCP — use POST /mcp (JSON-RPC 2.0)").with_status_code(200));
    } else {
        let _ = request.respond(tiny_http::Response::from_string("not found").with_status_code(404));
    }
}

fn handle_message(conn: &Connection, body: &str) -> Option<(u16, String)> {
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("parse error: {e}")}});
            return Some((200, err.to_string()));
        }
    };
    if let Some(arr) = v.as_array() {
        let mut out = Vec::new();
        for item in arr {
            if item.get("id").is_some() {
                out.push(handle_rpc(conn, item));
            }
        }
        if out.is_empty() {
            None
        } else {
            Some((200, Value::Array(out).to_string()))
        }
    } else if v.get("id").is_some() {
        Some((200, handle_rpc(conn, &v).to_string()))
    } else {
        None
    }
}

fn handle_rpc(conn: &Connection, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);
    let result: std::result::Result<Value, (i64, String)> = match method {
        "initialize" => {
            let proto = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(PROTOCOL);
            Ok(json!({
                "protocolVersion": proto,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "satofre", "version": env!("CARGO_PKG_VERSION") }
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools_list() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call_tool(conn, name, &args) {
                Ok(text) => {
                    let _ = report::update_snapshots(conn);
                    Ok(json!({
                    "content": [{ "type": "text", "text": text }],
                    "isError": false
                }))
                }
                Err(e) => Ok(json!({
                    "content": [{ "type": "text", "text": format!("erro: {e}") }],
                    "isError": true
                })),
            }
        }
        other => Err((-32601, format!("método desconhecido: {other}"))),
    };
    match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, msg)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } }),
    }
}

// ------------------------------------------------------------------ tools

fn tools_list() -> Value {
    json!([
        {
            "name": "get_accounts",
            "description": "Lista as contas com saldo atual (fiat em centavos e em reais; bitcoin em sats).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_categories",
            "description": "Lista as categorias cadastradas.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_transactions",
            "description": "Lista transações com filtros opcionais. Datas em AAAA-MM-DD.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "string", "description": "data inicial AAAA-MM-DD" },
                    "to": { "type": "string", "description": "data final AAAA-MM-DD" },
                    "account": { "type": "string", "description": "nome da conta" },
                    "category": { "type": "string" },
                    "search": { "type": "string", "description": "busca em descrição/categoria/conta" },
                    "limit": { "type": "integer", "description": "máximo de linhas (padrão 50)" }
                }
            }
        },
        {
            "name": "add_transaction",
            "description": "Lança uma despesa (amount negativo) ou receita (positivo). amount na moeda da conta: reais para conta fiat (ex.: -25.00), BTC para conta bitcoin (ex.: -0.0005). Cria a categoria se não existir.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "description": { "type": "string" },
                    "amount": { "type": "number", "description": "negativo = despesa, positivo = receita (na moeda da conta)" },
                    "account": { "type": "string" },
                    "category": { "type": "string" },
                    "excluded": { "type": "boolean", "description": "excluir de relatórios (padrão false)" }
                },
                "required": ["date", "description", "amount", "account", "category"]
            }
        },
        {
            "name": "add_transfer",
            "description": "Transferência entre duas contas (ex.: compra de BTC: conta BRL -> conta BTC). Cria as duas pernas ligadas; excluded padrão true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "description": { "type": "string" },
                    "from_account": { "type": "string" },
                    "to_account": { "type": "string" },
                    "from_amount": { "type": "number", "description": "valor positivo na moeda da conta de origem" },
                    "to_amount": { "type": "number", "description": "valor positivo na moeda da conta de destino" },
                    "category": { "type": "string", "description": "opcional (padrão Investimento)" },
                    "excluded": { "type": "boolean", "description": "padrão true" }
                },
                "required": ["date", "description", "from_account", "to_account", "from_amount", "to_amount"]
            }
        },
        {
            "name": "delete_transaction",
            "description": "Exclui uma transação pelo id (se for transferência, exclui as duas pernas).",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "integer" } },
                "required": ["id"]
            }
        },
        {
            "name": "set_price",
            "description": "Cadastra o preço do BTC em BRL numa data (usado para valorizar em reais e sats).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "btc_brl": { "type": "number" }
                },
                "required": ["date", "btc_brl"]
            }
        },
        {
            "name": "set_fx",
            "description": "Define o câmbio de uma moeda para BRL (ex.: USD -> 5.7373), usado nos ativos.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "currency": { "type": "string" },
                    "brl": { "type": "number" }
                },
                "required": ["currency", "brl"]
            }
        },
        {
            "name": "get_net_worth",
            "description": "Patrimônio atual: contas BRL, bitcoin (sats e R$), ativos e total em R$ e sats.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_month_summary",
            "description": "Resumo de um mês: receitas, despesas, sobra, fluxo em BTC e despesas por categoria.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "get_monthly_totals",
            "description": "Totais mensais: patrimônio, % vs mês anterior e ano anterior, receitas/despesas fiat, BTC comprado/vendido/renda/despesas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "end_month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "months": { "type": "integer", "description": "quantidade de meses (padrão 12)" }
                }
            }
        },
        {
            "name": "get_wealth_series",
            "description": "Série mensal de patrimônio (R$ e sats) dos últimos N meses.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "end_month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "months": { "type": "integer", "description": "padrão 12" }
                }
            }
        },
        {
            "name": "get_burn_rate",
            "description": "Burn rate do mês: gasto até agora, média diária, projeção de fechamento, mediana 12m e comparação.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "get_fixed_vs_variable",
            "description": "Despesas fixas (vinculadas a despesa fixa) vs variáveis no mês.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "get_statistics",
            "description": "Estatísticas: mediana de despesas 12m (e YoY), mediana em sats e cobertura do patrimônio em meses.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_sats_metrics",
            "description": "Sats ganhos e gastos por mês (convertendo fiat pelo preço da data) e stack velocity.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "end_month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "months": { "type": "integer", "description": "padrão 12" }
                }
            }
        },
        {
            "name": "set_excluded_category",
            "description": "Exclui (ou inclui de volta) uma categoria dos relatórios analíticos (burn rate, fixas vs variáveis, estatísticas).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "excluded": { "type": "boolean", "description": "true = excluir; false = incluir de volta" }
                },
                "required": ["name", "excluded"]
            }
        },
        {
            "name": "get_ath",
            "description": "Máxima histórica do patrimônio (R$) e stack máximo (sats), com datas e variação.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_fixed_expenses",
            "description": "Lista as despesas fixas com status no mês (pago/pendente/inativa).",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "add_fixed_expense",
            "description": "Cadastra uma despesa fixa mensal (valor em reais para conta fiat, ou BTC para conta bitcoin).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "amount": { "type": "number" },
                    "day": { "type": "integer", "description": "dia do mês (1-28)" },
                    "account": { "type": "string" },
                    "category": { "type": "string" }
                },
                "required": ["name", "amount", "day", "account", "category"]
            }
        },
        {
            "name": "pay_fixed_expense",
            "description": "Lança o pagamento de uma despesa fixa num mês (cria transação vinculada; amount opcional sobrescreve o valor).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "nome da despesa fixa" },
                    "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "amount": { "type": "number", "description": "opcional; na moeda da conta" }
                },
                "required": ["name"]
            }
        },
        {
            "name": "get_assets",
            "description": "Lista os ativos (ações, cripto, ETF...) com quantidade, preço, valor e dividendo diário estimado (por ação e total em sats).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "set_asset_dividend",
            "description": "Define o dividendo por ação POR DIA de um ativo, na moeda do ativo (ex.: SATA = 0.0502 USD/dia). Use 0 para zerar. O app estima o total diário em R$ e sats.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "dividend_per_share": { "type": "number" }
                },
                "required": ["name", "dividend_per_share"]
            }
        },
        {
            "name": "add_asset",
            "description": "Adiciona um ativo (kind: Ação, ETF, Cripto, Commodity ou Outro).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "kind": { "type": "string", "description": "Ação|ETF|Cripto|Commodity|Outro" },
                    "quantity": { "type": "number" },
                    "price": { "type": "number" },
                    "currency": { "type": "string", "description": "ex.: USD ou BRL" },
                    "dividend_per_share": { "type": "number", "description": "opcional: dividendo por ação por dia na moeda do ativo" }
                },
                "required": ["name", "kind", "quantity", "price", "currency"]
            }
        },
        {
            "name": "update_asset",
            "description": "Atualiza quantidade e/ou preço de um ativo pelo nome.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "quantity": { "type": "number" },
                    "price": { "type": "number" },
                    "dividend_per_share": { "type": "number" }
                },
                "required": ["name"]
            }
        },
        {
            "name": "get_profiles",
            "description": "Lista os perfis de preço médio (ex.: Bitcoin) com sats, custo, preço médio e resultado.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "add_profile",
            "description": "Cria um perfil de preço médio.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            }
        },
        {
            "name": "add_profile_line",
            "description": "Adiciona uma linha a um perfil de preço médio. kind: buy|sell|setup. sats = quantidade; amount_brl = total em reais.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": { "type": "string" },
                    "kind": { "type": "string", "description": "buy | sell | setup" },
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "sats": { "type": "integer" },
                    "amount_brl": { "type": "number" },
                    "comment": { "type": "string" }
                },
                "required": ["profile", "date", "sats", "amount_brl"]
            }
        }
    ])
}

// ------------------------------------------------------------------ helpers

fn arg_str<'a>(args: &'a Value, k: &str) -> Option<&'a str> {
    args.get(k).and_then(|v| v.as_str())
}

fn req_str(args: &Value, k: &str) -> Result<String> {
    arg_str(args, k)
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("parâmetro obrigatório ausente: {k}"))
}

fn num(v: &Value) -> Option<f64> {
    if let Some(f) = v.as_f64() {
        return Some(f);
    }
    v.as_str().and_then(|s| s.trim().replace(',', ".").parse().ok())
}

fn arg_f64(args: &Value, k: &str) -> Option<f64> {
    args.get(k).and_then(num)
}

fn req_f64(args: &Value, k: &str) -> Result<f64> {
    arg_f64(args, k).ok_or_else(|| anyhow!("parâmetro numérico obrigatório ausente: {k}"))
}

fn req_i64(args: &Value, k: &str) -> Result<i64> {
    if let Some(i) = args.get(k).and_then(|v| v.as_i64()) {
        return Ok(i);
    }
    if let Some(f) = arg_f64(args, k) {
        return Ok(f.round() as i64);
    }
    Err(anyhow!("parâmetro inteiro obrigatório ausente: {k}"))
}

fn to_units(v: f64, kind: &str) -> i64 {
    if kind == "btc" {
        (v * 1e8).round() as i64
    } else {
        (v * 100.0).round() as i64
    }
}

fn from_units(units: i64, kind: &str) -> f64 {
    if kind == "btc" {
        units as f64 / 1e8
    } else {
        units as f64 / 100.0
    }
}

fn current_month() -> String {
    Local::now().format("%Y-%m").to_string()
}

fn profile_summary(lines: &[db::ProfileLine]) -> (i64, i64, f64) {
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

// ------------------------------------------------------------------ dispatch

fn call_tool(conn: &Connection, name: &str, args: &Value) -> Result<String> {
    match name {
        "get_accounts" => {
            let bs = db::balances(conn)?;
            let arr: Vec<Value> = bs
                .iter()
                .map(|a| {
                    json!({
                        "name": a.name,
                        "kind": a.kind,
                        "currency": a.currency,
                        "balance_units": a.balance,
                        "balance": from_units(a.balance, &a.kind),
                        "formatted": db::fmt_amount(&a.kind, a.balance),
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "get_categories" => {
            let c = db::category_names(conn)?;
            Ok(json!(c).to_string())
        }
        "get_transactions" => {
            let from = arg_str(args, "from");
            let to = arg_str(args, "to");
            let account = arg_str(args, "account");
            let category = arg_str(args, "category");
            let search = arg_str(args, "search").map(|s| s.to_lowercase());
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(50) as usize;
            let mut out = Vec::new();
            for t in db::transactions(conn)? {
                if let Some(f) = from {
                    if t.date.as_str() < f {
                        continue;
                    }
                }
                if let Some(e) = to {
                    if t.date.as_str() > e {
                        continue;
                    }
                }
                if let Some(a) = account {
                    if !t.account.eq_ignore_ascii_case(a) {
                        continue;
                    }
                }
                if let Some(c) = category {
                    if !t.category.eq_ignore_ascii_case(c) {
                        continue;
                    }
                }
                if let Some(q) = &search {
                    let hay = format!(
                        "{} {} {}",
                        t.description.to_lowercase(),
                        t.category.to_lowercase(),
                        t.account.to_lowercase()
                    );
                    if !hay.contains(q) {
                        continue;
                    }
                }
                out.push(json!({
                    "id": t.id,
                    "date": t.date,
                    "description": t.description,
                    "category": t.category,
                    "account": t.account,
                    "amount_units": t.amount,
                    "amount": from_units(t.amount, &t.kind),
                    "formatted": db::fmt_amount(&t.kind, t.amount),
                    "excluded": t.excluded,
                    "pair_id": t.pair_id,
                    "fixed_expense_id": t.fixed_expense_id,
                    "fixed_ref": t.fixed_ref,
                }));
                if out.len() >= limit {
                    break;
                }
            }
            Ok(Value::Array(out).to_string())
        }
        "add_transaction" => {
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let description = req_str(args, "description")?;
            let amount = req_f64(args, "amount")?;
            let account = req_str(args, "account")?;
            let category = req_str(args, "category")?;
            let excluded = args.get("excluded").and_then(|v| v.as_bool()).unwrap_or(false);
            let (acc_id, kind) = db::find_account(conn, &account)?;
            let cat_id = db::get_or_create_category(conn, &category)?;
            let units = to_units(amount, &kind);
            let id = db::insert_tx(
                conn,
                &db::NewTx {
                    date,
                    description: description.clone(),
                    category_id: Some(cat_id),
                    account_id: acc_id,
                    amount: units,
                    excluded,
                    pair_id: None,
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            Ok(json!({"id": id, "description": description, "formatted": db::fmt_amount(&kind, units), "excluded": excluded}).to_string())
        }
        "add_transfer" => {
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let description = req_str(args, "description")?;
            let from = req_str(args, "from_account")?;
            let to = req_str(args, "to_account")?;
            let from_amount = req_f64(args, "from_amount")?;
            let to_amount = req_f64(args, "to_amount")?;
            let category = arg_str(args, "category").unwrap_or("Investimento").to_string();
            let excluded = args.get("excluded").and_then(|v| v.as_bool()).unwrap_or(true);
            let (from_id, from_kind) = db::find_account(conn, &from)?;
            let (to_id, to_kind) = db::find_account(conn, &to)?;
            if from_id == to_id {
                anyhow::bail!("conta de origem igual à de destino");
            }
            if from_amount <= 0.0 || to_amount <= 0.0 {
                anyhow::bail!("valores devem ser positivos");
            }
            let cat_id = db::get_or_create_category(conn, &category)?;
            let pid = db::next_pair_id(conn)?;
            let id1 = db::insert_tx(
                conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: Some(cat_id),
                    account_id: from_id,
                    amount: -to_units(from_amount, &from_kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            let id2 = db::insert_tx(
                conn,
                &db::NewTx {
                    date,
                    description: description.clone(),
                    category_id: Some(cat_id),
                    account_id: to_id,
                    amount: to_units(to_amount, &to_kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            Ok(json!({"pair_id": pid, "ids": [id1, id2],
                "from": format!("-{}", db::fmt_amount(&from_kind, to_units(from_amount, &from_kind))),
                "to": format!("+{}", db::fmt_amount(&to_kind, to_units(to_amount, &to_kind))),
                "excluded": excluded}).to_string())
        }
        "delete_transaction" => {
            let id = req_i64(args, "id")?;
            let pair = db::transactions(conn)?
                .into_iter()
                .find(|t| t.id == id)
                .and_then(|t| t.pair_id);
            if let Some(pid) = pair {
                db::delete_pair(conn, pid)?;
                Ok(json!({"deleted": id, "pair_id": pid, "message": "transferência excluída (2 pernas)"}).to_string())
            } else {
                db::delete_tx(conn, id)?;
                Ok(json!({"deleted": id}).to_string())
            }
        }
        "set_price" => {
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let btc_brl = req_f64(args, "btc_brl")?;
            conn.execute(
                "INSERT INTO prices(date, btc_brl) VALUES (?1,?2)
                 ON CONFLICT(date) DO UPDATE SET btc_brl = excluded.btc_brl",
                rusqlite::params![date, btc_brl],
            )?;
            Ok(json!({"date": date, "btc_brl": btc_brl}).to_string())
        }
        "set_fx" => {
            let cur = req_str(args, "currency")?;
            let brl = req_f64(args, "brl")?;
            db::set_fx(conn, &cur, brl)?;
            Ok(json!({"currency": cur.to_uppercase(), "brl": brl}).to_string())
        }
        "get_net_worth" => {
            let t = report::totals_now(conn);
            Ok(json!({
                "fiat_brl": t.fiat_cents as f64 / 100.0,
                "btc_sats": t.btc_sats,
                "btc_brl": t.price.map(|p| t.btc_sats as f64 / 1e8 * p),
                "assets_brl": t.assets_cents as f64 / 100.0,
                "assets_missing_fx": t.assets_missing_fx,
                "total_brl": t.total_brl_cents as f64 / 100.0,
                "total_sats": t.total_sats,
                "btc_price_brl": t.price,
            })
            .to_string())
        }
        "get_month_summary" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let m = report::month_report(conn, &month)?;
            let cats: Vec<Value> = m
                .by_category
                .iter()
                .map(|(c, v)| json!({"category": c, "amount_brl": *v as f64 / 100.0}))
                .collect();
            let price = report::latest_price(conn).unwrap_or(0.0);
            let btc_net_brl = (m.btc_in_sats - m.btc_out_sats) as f64 / 1e8 * price;
            let balance_all = (m.income_cents - m.expense_cents) as f64 / 100.0 + btc_net_brl;
            Ok(json!({
                "month": m.month,
                "income_brl": m.income_cents as f64 / 100.0,
                "expenses_brl": m.expense_cents as f64 / 100.0,
                "balance_brl": (m.income_cents - m.expense_cents) as f64 / 100.0,
                "btc_received_sats": m.btc_in_sats,
                "btc_sent_sats": m.btc_out_sats,
                "btc_received_brl": m.btc_in_sats as f64 / 1e8 * price,
                "btc_sent_brl": m.btc_out_sats as f64 / 1e8 * price,
                "balance_with_btc_brl": balance_all,
                "btc_bought_sats": m.btc_bought_sats,
                "btc_sold_sats": m.btc_sold_sats,
                "btc_asset_purchases_sats": m.btc_asset_sats,
                "btc_net_change_sats": m.btc_net_change_sats,
                "btc_other_sats": m.btc_other_sats,
                "btc_price_brl_used": price,
                "expenses_by_category": cats,
            })
            .to_string())
        }
        "get_ath" => {
            let a = report::ath_and_max(conn)?;
            Ok(json!({
                "ath_brl": a.ath_cents as f64 / 100.0,
                "ath_date": a.ath_date,
                "decline_from_ath_pct": a.decline_pct,
                "max_stack_sats": a.max_stack,
                "max_stack_date": a.max_stack_date,
                "stack_decline_pct": a.stack_decline_pct,
                "now_brl": a.now_cents as f64 / 100.0,
                "now_sats": a.now_sats,
                "max_drawdown_pct": a.max_drawdown_pct,
                "max_drawdown_date": a.max_drawdown_date,
                "days_under_water": a.days_under_water,
                "btc_price_to_hit_ath": a.btc_price_to_ath,
            })
            .to_string())
        }
        "get_fixed_expenses" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let paid = db::fixed_paid_map(conn, &month)?;
            let arr: Vec<Value> = db::fixed_expenses(conn)?
                .iter()
                .map(|f| {
                    let status = if !f.enabled {
                        "inativa"
                    } else if paid.contains_key(&f.id) {
                        "pago"
                    } else {
                        "pendente"
                    };
                    json!({
                        "id": f.id,
                        "name": f.name,
                        "amount": from_units(f.amount, &f.account_kind),
                        "formatted": db::fmt_amount(&f.account_kind, f.amount),
                        "day": f.day,
                        "account": f.account_name,
                        "category": f.category_name,
                        "enabled": f.enabled,
                        "month": month,
                        "status": status,
                        "paid_transaction_id": paid.get(&f.id),
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "add_fixed_expense" => {
            let name = req_str(args, "name")?;
            let amount = req_f64(args, "amount")?;
            let day = req_i64(args, "day")?;
            if !(1..=28).contains(&day) {
                anyhow::bail!("dia deve ser entre 1 e 28");
            }
            let account = req_str(args, "account")?;
            let category = req_str(args, "category")?;
            let (acc_id, kind) = db::find_account(conn, &account)?;
            let cat_id = db::get_or_create_category(conn, &category)?;
            let units = to_units(amount, &kind);
            let id = db::insert_fixed(
                conn,
                &db::NewFixed {
                    name: name.clone(),
                    amount: units,
                    day,
                    account_id: acc_id,
                    category_id: Some(cat_id),
                    enabled: true,
                },
            )?;
            Ok(json!({"id": id, "name": name, "formatted": db::fmt_amount(&kind, units), "day": day}).to_string())
        }
        "pay_fixed_expense" => {
            let name = req_str(args, "name")?;
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let paid = db::fixed_paid_map(conn, &month)?;
            let fixed = db::fixed_expenses(conn)?
                .into_iter()
                .find(|f| f.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("despesa fixa não encontrada: {name}"))?;
            if paid.contains_key(&fixed.id) {
                anyhow::bail!("'{name}' já está paga em {month}");
            }
            let amount_units = match arg_f64(args, "amount") {
                Some(v) => to_units(v, &fixed.account_kind),
                None => fixed.amount,
            };
            let date = format!("{}-{:02}", month, fixed.day.clamp(1, 28));
            let id = db::insert_tx(
                conn,
                &db::NewTx {
                    date: date.clone(),
                    description: fixed.name.clone(),
                    category_id: fixed.category_id,
                    account_id: fixed.account_id,
                    amount: -amount_units,
                    excluded: false,
                    pair_id: None,
                    fixed_expense_id: Some(fixed.id),
                    fixed_ref: Some(month.clone()),
                },
            )?;
            Ok(json!({"transaction_id": id, "name": fixed.name, "date": date,
                "formatted": db::fmt_amount(&fixed.account_kind, -amount_units), "month": month}).to_string())
        }
        "get_assets" => {
            let price_brl = report::latest_price(conn).unwrap_or(0.0);
            let arr: Vec<Value> = db::assets(conn)?
                .iter()
                .map(|a| {
                    let rate = if a.currency.eq_ignore_ascii_case("BRL") {
                        1.0
                    } else {
                        report::fx_rate(conn, &a.currency).unwrap_or(0.0)
                    };
                    let daily_brl = a.quantity * a.dividend_per_share * rate;
                    let daily_sats = if price_brl > 0.0 {
                        Some(daily_brl / price_brl * 1e8)
                    } else {
                        None
                    };
                    json!({
                        "name": a.name,
                        "kind": a.kind,
                        "quantity": a.quantity,
                        "price": a.price,
                        "currency": a.currency,
                        "value": a.quantity * a.price,
                        "dividend_per_share": a.dividend_per_share,
                        "daily_dividend_brl": daily_brl,
                        "daily_dividend_sats": daily_sats,
                        "monthly_dividend_sats": daily_sats.map(|s| s * 30.0),
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "set_asset_dividend" => {
            let name = req_str(args, "name")?;
            let div = req_f64(args, "dividend_per_share")?;
            if div < 0.0 || !div.is_finite() {
                anyhow::bail!("dividend_per_share inválido");
            }
            let assets = db::assets(conn)?;
            let a = assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("ativo não encontrado: {name}"))?;
            db::update_asset(conn, a.id, &a.name, &a.kind, a.quantity, a.price, &a.currency, div)?;
            let (brl, sats) = report::daily_dividend(conn);
            Ok(json!({"name": a.name, "dividend_per_share": div, "currency": a.currency,
                "total_daily_brl": brl, "total_daily_sats": sats}).to_string())
        }
        "add_asset" => {
            let name = req_str(args, "name")?;
            let kind = req_str(args, "kind")?;
            let quantity = req_f64(args, "quantity")?;
            let price = req_f64(args, "price")?;
            let currency = req_str(args, "currency")?.to_uppercase();
            let dividend = arg_f64(args, "dividend_per_share").unwrap_or(0.0);
            let id = db::insert_asset(conn, &name, &kind, quantity, price, &currency, dividend)?;
            Ok(json!({"id": id, "name": name}).to_string())
        }
        "update_asset" => {
            let name = req_str(args, "name")?;
            let assets = db::assets(conn)?;
            let a = assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("ativo não encontrado: {name}"))?;
            let quantity = arg_f64(args, "quantity").unwrap_or(a.quantity);
            let price = arg_f64(args, "price").unwrap_or(a.price);
            let dividend = arg_f64(args, "dividend_per_share").unwrap_or(a.dividend_per_share);
            db::update_asset(conn, a.id, &a.name, &a.kind, quantity, price, &a.currency, dividend)?;
            Ok(json!({"name": a.name, "quantity": quantity, "price": price}).to_string())
        }
        "get_profiles" => {
            let price = report::latest_price(conn);
            let arr: Vec<Value> = db::profiles(conn)?
                .iter()
                .map(|p| {
                    let lines = db::profile_lines(conn, p.id).unwrap_or_default();
                    let (qty, cost, avg_cpb) = profile_summary(&lines);
                    let avg_brl = avg_cpb / 100.0;
                    let pct = match price {
                        Some(pr) if avg_brl > 0.0 => Some((pr / avg_brl - 1.0) * 100.0),
                        _ => None,
                    };
                    json!({
                        "name": p.name,
                        "lines": lines.len(),
                        "sats": qty,
                        "cost_brl": cost as f64 / 100.0,
                        "avg_price_brl_per_btc": avg_brl,
                        "current_price_brl_per_btc": price,
                        "result_pct": pct,
                    })
                })
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "add_profile" => {
            let name = req_str(args, "name")?;
            let id = db::insert_profile(conn, &name)?;
            Ok(json!({"id": id, "name": name}).to_string())
        }
        "add_profile_line" => {
            let profile = req_str(args, "profile")?;
            let p = db::profiles(conn)?
                .into_iter()
                .find(|p| p.name.eq_ignore_ascii_case(&profile))
                .ok_or_else(|| anyhow!("perfil não encontrado: {profile}"))?;
            let date = req_str(args, "date")?;
            if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                anyhow::bail!("data inválida — use AAAA-MM-DD");
            }
            let kind = arg_str(args, "kind").unwrap_or("buy").to_lowercase();
            if !matches!(kind.as_str(), "buy" | "sell" | "setup") {
                anyhow::bail!("kind deve ser buy, sell ou setup");
            }
            let sats = req_i64(args, "sats")?;
            if sats <= 0 {
                anyhow::bail!("sats deve ser > 0");
            }
            let amount_brl = req_f64(args, "amount_brl")?;
            let cents = (amount_brl * 100.0).round() as i64;
            let comment = arg_str(args, "comment").unwrap_or("");
            let id = db::insert_line(conn, p.id, &kind, &date, sats, cents, comment)?;
            Ok(json!({"id": id, "profile": p.name, "sats": sats, "amount_brl": amount_brl}).to_string())
        }
        "get_monthly_totals" => {
            let end_month = arg_str(args, "end_month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let n = args.get("months").and_then(|v| v.as_i64()).unwrap_or(12).clamp(1, 48) as usize;
            let arr: Vec<Value> = report::monthly_totals(conn, &end_month, n)?
                .into_iter()
                .map(|m| json!({
                    "month": m.month,
                    "total_brl": if m.total_cents >= 0 { Some(m.total_cents as f64 / 100.0) } else { None },
                    "pct_prev_month": m.pct_prev_month,
                    "pct_prev_year": m.pct_prev_year,
                    "income_brl": m.income_cents as f64 / 100.0,
                    "expenses_brl": m.expense_cents as f64 / 100.0,
                    "btc_bought_sats": m.btc_bought_sats,
                    "btc_sold_sats": m.btc_sold_sats,
                    "btc_income_sats": m.btc_income_sats,
                    "btc_expense_sats": m.btc_expense_sats,
                }))
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "get_wealth_series" => {
            let end_month = arg_str(args, "end_month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let n = args.get("months").and_then(|v| v.as_i64()).unwrap_or(12).clamp(1, 48) as usize;
            let arr: Vec<Value> = report::monthly_series(conn, &end_month, n)?
                .into_iter()
                .map(|r| json!({
                    "month": r.month,
                    "total_brl": if r.value_cents >= 0 { Some(r.value_cents as f64 / 100.0) } else { None },
                    "btc_sats": if r.btc_sats >= 0 { Some(r.btc_sats) } else { None },
                }))
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "get_burn_rate" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let b = report::burn_rate(conn, &month)?;
            Ok(json!({
                "month": b.month,
                "spent_so_far_brl": b.spent_cents as f64 / 100.0,
                "days_elapsed": b.days_elapsed,
                "days_in_month": b.days_in_month,
                "avg_daily_brl": b.avg_daily_cents as f64 / 100.0,
                "projected_month_end_brl": b.projected_cents.map(|p| p as f64 / 100.0),
                "median_month_12m_brl": b.median_cents as f64 / 100.0,
                "vs_median_pct": b.vs_median_pct,
            })
            .to_string())
        }
        "get_fixed_vs_variable" => {
            let month = arg_str(args, "month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let f = report::fixed_vs_variable(conn, &month)?;
            let total = (f.fixed_cents + f.variable_cents).max(1);
            Ok(json!({
                "month": month,
                "fixed_brl": f.fixed_cents as f64 / 100.0,
                "variable_brl": f.variable_cents as f64 / 100.0,
                "fixed_pct": f.fixed_cents as f64 / total as f64 * 100.0,
                "variable_pct": f.variable_cents as f64 / total as f64 * 100.0,
            })
            .to_string())
        }
        "get_statistics" => {
            let st = report::statistics(conn)?;
            let sm = report::stack_metrics(conn);
            let t = report::totals_now(conn);
            let usd = report::fx_rate(conn, "USD").filter(|r| *r > 0.0).map(|r| t.total_brl_cents as f64 / 100.0 / r);
            Ok(json!({
                "median_expenses_12m_brl": st.median_expenses_cents as f64 / 100.0,
                "median_expenses_prev_12m_brl": st.median_prev_cents as f64 / 100.0,
                "median_expenses_yoy_pct": st.yoy_pct,
                "median_expenses_12m_sats": st.median_sats,
                "wealth_coverage_months": st.coverage_months,
                "stack_sats": sm.sats,
                "stack_pct_of_supply": sm.pct_supply,
                "people_with_same_stack": sm.people_same_stack,
                "total_usd": usd,
            })
            .to_string())
        }
        "get_sats_metrics" => {
            let end_month = arg_str(args, "end_month").map(|s| s.to_string()).unwrap_or_else(current_month);
            let n = args.get("months").and_then(|v| v.as_i64()).unwrap_or(12).clamp(1, 48) as usize;
            let arr: Vec<Value> = report::sats_metrics(conn, &end_month, n)?
                .into_iter()
                .map(|m| json!({
                    "month": m.month,
                    "earned_sats": m.earned_sats,
                    "spent_sats": m.spent_sats,
                    "bought_sats": m.bought_sats,
                    "sold_sats": m.sold_sats,
                    "stack_velocity_sats": m.velocity_sats,
                }))
                .collect();
            Ok(Value::Array(arr).to_string())
        }
        "set_excluded_category" => {
            let name = req_str(args, "name")?;
            let excluded = args.get("excluded").and_then(|v| v.as_bool()).unwrap_or(true);
            if excluded {
                conn.execute("INSERT OR IGNORE INTO excluded_categories(name) VALUES (?1)", [&name])?;
            } else {
                conn.execute("DELETE FROM excluded_categories WHERE name = ?1 COLLATE NOCASE", [&name])?;
            }
            Ok(json!({"name": name, "excluded": excluded, "all": db::excluded_categories(conn)?}).to_string())
        }
        other => Err(anyhow!("ferramenta desconhecida: {other}")),
    }
}
