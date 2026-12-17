use anyhow::{anyhow, Result};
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

mod handlers;
mod schema;

use handlers::call_tool;
use schema::tools_list;
