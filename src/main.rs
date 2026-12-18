mod backup;
mod db;
mod import;
mod market;
mod mcp;
mod report;
mod splash;
mod tui;

use anyhow::Result;
use std::io::IsTerminal;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "satofre", version, about = "Finanças pessoais em sats — TUI local, offline, em Rust")]
struct Cli {
    /// Caminho do banco SQLite (padrão: satofre.db ao lado do executável)
    #[arg(long, global = true)]
    db: Option<String>,
    /// Senha do banco criptografado (ou variável de ambiente SATOFRE_PASSWORD)
    #[arg(long, global = true)]
    db_password: Option<String>,
    /// Não busca dados de mercado na internet (a TUI atualiza preço/indicadores a cada 15 min)
    #[arg(long, global = true)]
    offline: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Cria uma conta (ex.: satofre account "Conta Exemplo" --currency BRL)
    Account {
        name: String,
        /// fiat ou btc
        #[arg(long, default_value = "fiat")]
        kind: String,
        /// Código da moeda (BRL, USD…); ignorado para btc
        #[arg(long, default_value = "BRL")]
        currency: String,
    },
    /// Importa transações de um CSV (formato Valt ou do próprio satofre)
    Import { file: String },
    /// Exporta todas as transações para CSV
    Export { file: String },
    /// Mostra saldos por conta e total
    Balance,
    /// Lança uma transação (valor negativo = despesa, positivo = receita)
    Add {
        date: String,
        description: String,
        #[arg(allow_negative_numbers = true)]
        amount: f64,
        account: String,
        category: String,
    },
    /// Define o preço do BTC em BRL numa data (YYYY-MM-DD)
    Price { date: String, btc_brl: f64 },
    /// Define a taxa de câmbio de uma moeda para BRL (ex.: satofre fx USD 5.70)
    Fx { currency: String, brl: f64 },
    /// Atualiza dados de mercado online: preço do BTC, histórico diário, câmbio USD e indicadores
    Market,
    /// Importa preços do BTC em BRL de um CSV (colunas: date,btc_brl)
    PriceImport { file: String },
    /// Alterna uma categoria na lista de categorias excluídas dos relatórios analíticos
    ExcludeCategory { name: String },
    /// Cria um backup criptografado de todos os dados (para levar a outro PC)
    Backup {
        file: String,
        /// Senha do backup (se omitida, pergunta no terminal)
        #[arg(long)]
        password: Option<String>,
    },
    /// Restaura um backup criptografado, substituindo os dados do banco
    Restore {
        file: String,
        /// Senha do backup (se omitida, pergunta no terminal)
        #[arg(long)]
        password: Option<String>,
        /// Sobrescreve um banco que já tem dados
        #[arg(long)]
        force: bool,
    },
    /// Criptografa o banco em uso (SQLCipher) — pede a senha nova
    Encrypt {
        /// Nova senha (se omitida, pergunta no terminal)
        #[arg(long)]
        new_password: Option<String>,
    },
    /// Remove a senha do banco (volta para texto claro)
    Decrypt,
    /// Troca a senha do banco criptografado
    Rekey {
        /// Nova senha (se omitida, pergunta no terminal)
        #[arg(long)]
        new_password: Option<String>,
    },
    /// Sobe o servidor MCP local (HTTP JSON-RPC em http://127.0.0.1:<porta>/mcp)
    Mcp {
        /// Porta local
        #[arg(long, default_value_t = 5200)]
        port: u16,
    },
    /// Abre a TUI
    Tui,
}

#[cfg(unix)]
fn reset_sigpipe() {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL); }
}
#[cfg(not(unix))]
fn reset_sigpipe() {}

fn default_db_path() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("satofre.db");
        }
    }
    std::path::PathBuf::from("satofre.db")
}

fn db_password(cli: &Cli) -> Result<Option<String>> {
    if let Some(p) = &cli.db_password {
        return Ok(Some(p.clone()));
    }
    if let Ok(p) = std::env::var("SATOFRE_PASSWORD") {
        if !p.is_empty() {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

fn ask_secret(label: &str) -> Result<String> {
    rpassword::prompt_password(label).map_err(|e| {
        anyhow::anyhow!("não consegui ler a senha do terminal ({e}) — use --db-password ou SATOFRE_PASSWORD")
    })
}

fn prompt_new_password(flag: &Option<String>) -> Result<String> {
    let pw = match flag {
        Some(p) => p.clone(),
        None => ask_secret("Nova senha do banco: ")?,
    };
    if pw.is_empty() {
        anyhow::bail!("senha vazia não é permitida");
    }
    if flag.is_none() {
        let p2 = ask_secret("Repita a nova senha: ")?;
        if pw != p2 {
            anyhow::bail!("as senhas não conferem");
        }
    }
    Ok(pw)
}

fn main() {
    reset_sigpipe();
    let cli = Cli::parse();
    let wants_tui = matches!(&cli.cmd, None | Some(Cmd::Tui));
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if let Err(e) = run_cli(cli) {
        eprintln!("\nErro: {e:#}");
        if wants_tui && interactive {
            eprintln!("Pressione Enter para fechar...");
            let mut s = String::new();
            let _ = std::io::stdin().read_line(&mut s);
        }
        std::process::exit(1);
    }
}

fn run_cli(cli: Cli) -> Result<()> {
    let db_path = cli
        .db
        .clone()
        .unwrap_or_else(|| default_db_path().to_string_lossy().to_string());
    let wants_tui = matches!(&cli.cmd, None | Some(Cmd::Tui));
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();

    // comandos que operam no arquivo diretamente
    match &cli.cmd {
        Some(Cmd::Encrypt { new_password }) => {
            let pw = prompt_new_password(new_password)?;
            db::encrypt_file(&db_path, &pw)?;
            return Ok(());
        }
        Some(Cmd::Decrypt) => {
            let pw = match db_password(&cli)? {
                Some(p) => p,
                None => ask_secret("Senha do banco: ")?,
            };
            db::decrypt_file(&db_path, &pw)?;
            return Ok(());
        }
        _ => {}
    }

    let mut password = db_password(&cli)?;
    if db::is_encrypted_file(&db_path) && password.is_none() {
        // na abertura da TUI, anima a moeda de BTC carregando antes de pedir a senha
        if wants_tui && interactive {
            let _ = splash::play();
        }
        loop {
            let pw = ask_secret("Senha do banco: ")?;
            if pw.is_empty() {
                println!("\nSenha vazia — tente novamente (Ctrl+C para sair).");
                continue;
            }
            match db::open(&db_path, Some(&pw)) {
                Ok(_) => {
                    password = Some(pw);
                    break;
                }
                Err(e) => {
                    if e.to_string().contains("senha incorreta") {
                        println!("\n✗ Senha incorreta. Tente novamente (Ctrl+C para sair).");
                    } else {
                        return Err(e);
                    }
                }
            }
        }
    }
    let mut conn = db::open(&db_path, password.as_deref())?;
    let offline = cli.offline || std::env::var("SATOFRE_OFFLINE").is_ok_and(|v| v == "1");
    match cli.cmd.unwrap_or(Cmd::Tui) {
        Cmd::Encrypt { .. } | Cmd::Decrypt => unreachable!(),
        Cmd::Rekey { new_password } => {
            if password.is_none() {
                anyhow::bail!("o banco não está criptografado — use encrypt primeiro");
            }
            let new = prompt_new_password(&new_password)?;
            db::rekey(&conn, &new)?;
            println!("senha do banco alterada");
        }
        Cmd::Account { name, kind, currency } => {
            let kind = kind.to_lowercase();
            let cur = if kind == "btc" { "BTC".to_string() } else { currency.to_uppercase() };
            let id = db::get_or_create_account(&conn, &name, &kind, &cur)?;
            println!("conta ok: {name} [{cur}] (id {id})");
        }
        Cmd::Import { file } => {
            if !std::path::Path::new(&file).exists() {
                anyhow::bail!(
                    "arquivo não encontrado: '{file}'\n  use o caminho até o CSV (ex.: .\\Valt-Windows-v0.3.5.2\\valt-transactions-15-12-26.csv) ou copie o arquivo para a pasta atual"
                );
            }
            let (n, s) = import::import_csv(&mut conn, &file)?;
            println!("importadas {n} linhas (ignoradas {s})");
            if n == 0 {
                println!("nenhuma linha importada — o CSV precisa do cabeçalho date,description,amount,account,to_account,to_amount,category");
            }
            print_balance(&conn)?;
        }
        Cmd::Export { file } => {
            let n = import::export_csv(&conn, &file)?;
            println!("exportadas {n} transações para {file}");
        }
        Cmd::Balance => print_balance(&conn)?,
        Cmd::Add {
            date,
            description,
            amount,
            account,
            category,
        } => {
            let (acc_id, kind) = db::find_account(&conn, &account)?;
            let cat_id = db::get_or_create_category(&conn, &category)?;
            let units = if kind == "btc" {
                (amount * 1e8).round() as i64
            } else {
                (amount * 100.0).round() as i64
            };
            conn.execute(
                "INSERT INTO transactions(date, description, category_id, account_id, amount)
                 VALUES (?1,?2,?3,?4,?5)",
                rusqlite::params![date, description, cat_id, acc_id, units],
            )?;
            println!("ok: {description} {}", db::fmt_amount(&kind, units));
            print_balance(&conn)?;
        }
        Cmd::Price { date, btc_brl } => {
            conn.execute(
                "INSERT INTO prices(date, btc_brl) VALUES (?1,?2)
                 ON CONFLICT(date) DO UPDATE SET btc_brl = excluded.btc_brl",
                rusqlite::params![date, btc_brl],
            )?;
            println!("preço {date} = R$ {btc_brl:.2}");
        }
        Cmd::Fx { currency, brl } => {
            db::set_fx(&conn, &currency, brl)?;
            println!("câmbio {currency} = R$ {brl:.4}");
        }
        Cmd::Market => {
            println!("buscando dados de mercado (Coinbase, Binance, Frankfurter, bitcoin.com, alternative.me, CoinGecko)…");
            let msg = market::update(&conn)?;
            println!("{msg}");
            if let Some(r) = market::get(&conn, "last_update") {
                if !r.extra.is_empty() {
                    println!("avisos: {}", r.extra);
                }
            }
        }
        Cmd::PriceImport { file } => {
            if !std::path::Path::new(&file).exists() {
                anyhow::bail!("arquivo não encontrado: {file}");
            }
            let text = std::fs::read_to_string(&file)?;
            let mut n = 0usize;
            for line in text.lines() {
                let l = line.trim();
                if l.is_empty() || l.to_lowercase().starts_with("date") {
                    continue;
                }
                let parts: Vec<&str> = l
                    .split(|c| c == ',' || c == ';' || c == '\t')
                    .map(|x| x.trim())
                    .collect();
                if parts.len() < 2 {
                    continue;
                }
                let date = parts[0];
                if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
                    continue;
                }
                let Ok(v) = parts[1].parse::<f64>() else {
                    continue;
                };
                if v <= 0.0 {
                    continue;
                }
                conn.execute(
                    "INSERT INTO prices(date, btc_brl) VALUES (?1,?2)
                     ON CONFLICT(date) DO UPDATE SET btc_brl = excluded.btc_brl",
                    rusqlite::params![date, v],
                )?;
                n += 1;
            }
            report::update_snapshots(&conn)?;
            println!("{n} preços importados de {file}");
        }
        Cmd::ExcludeCategory { name } => {
            let added = db::toggle_excluded_category(&conn, &name)?;
            println!(
                "categoria '{name}' {} das excluídas dos relatórios",
                if added { "adicionada" } else { "removida" }
            );
        }
        Cmd::Backup { file, password } => {
            let (pw, confirm) = match password {
                Some(p) => (p, false),
                None => (ask_secret("Senha do backup: ")?, true),
            };
            if pw.is_empty() {
                anyhow::bail!("senha vazia não é permitida");
            }
            if confirm {
                let pw2 = ask_secret("Repita a senha: ")?;
                if pw != pw2 {
                    anyhow::bail!("as senhas não conferem");
                }
            }
            let n = backup::backup(&conn, &file, &pw)?;
            println!("backup criptografado criado: {file} ({n} tabelas, Argon2id + XChaCha20-Poly1305)");
        }
        Cmd::Restore { file, password, force } => {
            if !force && backup::has_data(&conn)? {
                anyhow::bail!(
                    "o banco '{db_path}' já tem dados — use --force para sobrescrever ou aponte --db para um banco novo"
                );
            }
            let pw = match password {
                Some(p) => p,
                None => ask_secret("Senha do backup: ")?,
            };
            let summary = backup::restore(&conn, &file, &pw)?;
            println!("backup restaurado em '{db_path}': {summary}");
            print_balance(&conn)?;
        }
        Cmd::Tui => tui::run(&mut conn, &db_path, password.clone(), offline)?,
        Cmd::Mcp { port } => mcp::serve(&conn, port)?,
    }
    let _ = report::update_snapshots(&conn);
    Ok(())
}

fn print_balance(conn: &rusqlite::Connection) -> Result<()> {
    let bs = db::balances(conn)?;
    let mut fiat_cents = 0i64;
    let mut btc_sats = 0i64;
    for a in &bs {
        println!("{:<16} {:>18}", a.name, db::fmt_amount(&a.kind, a.balance));
        if a.kind == "btc" {
            btc_sats += a.balance;
        } else if a.currency == "BRL" {
            fiat_cents += a.balance;
        }
    }
    if let Some(p) = db::latest_price(conn, "9999-12-31")? {
        let total_brl = fiat_cents as f64 / 100.0 + btc_sats as f64 / 1e8 * p;
        let total_sats = btc_sats + (fiat_cents as f64 / 100.0 / p * 1e8) as i64;
        println!("{}", "-".repeat(36));
        println!("{:<16} {:>18}", "TOTAL", db::fmt_brl((total_brl * 100.0).round() as i64));
        println!("{:<16} {:>18}", "em sats", format!("{total_sats} sats"));
    } else {
        println!("(sem preço do BTC — use: satofre price YYYY-MM-DD <btc_brl>)");
    }
    Ok(())
}
