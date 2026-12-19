//! "Pedir ao agente": abre um terminal novo com o Claude Code já conectado ao
//! servidor MCP do satofre, pronto para lançar gastos por conversa.
//!
//! O terminal roda um script gerado na pasta temporária, que acha o `claude`,
//! carrega só o MCP do satofre e passa instruções em português. No Windows
//! usa o Claude Code nativo se existir; senão, o do WSL (o MCP em 127.0.0.1 é
//! alcançável de dentro do WSL).

use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Comando com saída descartada: avisos do terminal não podem sujar a TUI.
fn quiet(program: &str) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

/// Ferramentas só de leitura liberadas sem perguntar; as que gravam pedem
/// confirmação no próprio Claude Code.
const READ_TOOLS: &[&str] = &[
    "get_accounts",
    "get_categories",
    "get_transactions",
    "get_fixed_expenses",
    "get_assets",
    "get_net_worth",
    "get_month_summary",
    "get_profiles",
];

fn instructions(today: &str) -> String {
    format!(
        "Você é o assistente do satofre, app de finanças pessoais em sats do usuário. \
Hoje é {today}. Use as ferramentas MCP do servidor satofre para consultar e lançar dados. \
Antes de lançar: consulte as contas e categorias existentes e prefira usá-las; \
se faltar valor, conta ou data, pergunte (data padrão: hoje). \
Mostre o lançamento proposto (data, descrição, valor, conta, categoria) e só grave depois \
que o usuário confirmar. Despesa é valor negativo; o valor vai na moeda da conta \
(reais para fiat, BTC para conta bitcoin). Compra de BTC é transferência (add_transfer). \
Para pagar uma despesa fixa do mês use pay_fixed_expense. \
Dividendos diários de ativos com crédito automático (set_asset_dividend com credit_account) são \
lançados sozinhos com valor estimado; para corrigir um dia, apague o lançamento automático \
(delete_transaction) e lance o valor real com a descrição 'Dividendos <ativo> (dd/mm)'. \
Responda em português, curto."
    )
}

fn mcp_json(port: u16) -> String {
    format!(r#"{{"mcpServers":{{"satofre":{{"type":"http","url":"http://127.0.0.1:{port}/mcp"}}}}}}"#)
}

fn allowed_tools() -> String {
    READ_TOOLS
        .iter()
        .map(|t| format!("mcp__satofre__{t}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Script bash que acha o claude e o inicia com o MCP do satofre.
fn bash_script(port: u16, today: &str) -> String {
    format!(
        r#"#!/usr/bin/env bash
export PATH="$HOME/.local/bin:$HOME/.npm-global/bin:$HOME/.claude/local:/opt/homebrew/bin:/usr/local/bin:$PATH"
mkdir -p "$HOME/.satofre/agente" && cd "$HOME/.satofre/agente"
if ! command -v claude >/dev/null 2>&1; then
  echo "Claude Code não encontrado. Instale em https://claude.com/claude-code e tente de novo."
  read -r -p "Enter para fechar " _
  exit 1
fi
PROMPT=$(cat <<'SATOFRE_EOF'
{instr}
SATOFRE_EOF
)
echo "satofre · agente conectado ao MCP em http://127.0.0.1:{port}/mcp"
echo "Ex.: \"gastei 45,90 no mercado hoje no Nubank\""
echo
exec claude --strict-mcp-config --mcp-config '{json}' --allowedTools '{tools}' --append-system-prompt "$PROMPT"
"#,
        instr = instructions(today),
        json = mcp_json(port),
        tools = allowed_tools(),
    )
}

fn write_script(name: &str, content: &str) -> Result<PathBuf> {
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, content.replace("\r\n", "\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(path)
}

/// C:\Users\x\AppData\Local\Temp\a.sh → /mnt/c/Users/x/AppData/Local/Temp/a.sh
#[cfg_attr(not(windows), allow(dead_code))]
fn to_wsl_path(p: &Path) -> Option<String> {
    let s = p.to_str()?.replace('\\', "/");
    let (drive, rest) = s.split_once(":/")?;
    if drive.len() != 1 {
        return None;
    }
    Some(format!("/mnt/{}/{}", drive.to_ascii_lowercase(), rest))
}

/// Abre o terminal com o agente. `port` é a porta do MCP já ligado.
pub fn launch(port: u16) -> Result<()> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    if let Ok(cmd) = std::env::var("SATOFRE_AGENT_CMD") {
        // escape para quem usa outro terminal/agente: {port} é substituído
        return spawn_shell(&cmd.replace("{port}", &port.to_string()));
    }
    launch_platform(port, &today)
}

#[cfg(windows)]
fn launch_platform(port: u16, today: &str) -> Result<()> {
    let native = Command::new("where")
        .arg("claude")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let has_wt = Command::new("where")
        .arg("wt")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let run: Vec<String> = if native {
        let instr = instructions(today).replace('"', "'");
        let cmd = format!(
            "@echo off\r\nif not exist \"%USERPROFILE%\\.satofre\\agente\" mkdir \"%USERPROFILE%\\.satofre\\agente\"\r\ncd /d \"%USERPROFILE%\\.satofre\\agente\"\r\nclaude --strict-mcp-config --mcp-config \"{}\" --allowedTools \"{}\" --append-system-prompt \"{}\"\r\n",
            mcp_json(port).replace('"', "\\\""),
            allowed_tools(),
            instr
        );
        let path = std::env::temp_dir().join("satofre-agente.cmd");
        std::fs::write(&path, cmd)?;
        vec!["cmd".into(), "/k".into(), path.display().to_string()]
    } else {
        let path = write_script("satofre-agente.sh", &bash_script(port, today))?;
        let wsl = to_wsl_path(&path).ok_or_else(|| anyhow!("caminho temporário inválido"))?;
        vec!["wsl.exe".into(), "-e".into(), "bash".into(), "-l".into(), wsl]
    };
    let status = if has_wt {
        quiet("wt.exe").args(["-w", "new", "--title", "satofre · agente"]).args(&run).spawn()
    } else {
        quiet("cmd").args(["/c", "start", "satofre · agente"]).args(&run).spawn()
    };
    status.map(|_| ()).map_err(|e| anyhow!("não consegui abrir o terminal: {e}"))
}

#[cfg(target_os = "macos")]
fn launch_platform(port: u16, today: &str) -> Result<()> {
    let path = write_script("satofre-agente.command", &bash_script(port, today))?;
    quiet("open")
        .args(["-a", "Terminal"])
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| anyhow!("não consegui abrir o Terminal: {e}"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn launch_platform(port: u16, today: &str) -> Result<()> {
    let path = write_script("satofre-agente.sh", &bash_script(port, today))?;
    let script = path.display().to_string();
    let attempts: [(&str, Vec<&str>); 6] = [
        ("x-terminal-emulator", vec!["-e", "bash", &script]),
        ("gnome-terminal", vec!["--", "bash", &script]),
        ("konsole", vec!["-e", "bash", &script]),
        ("kitty", vec!["bash", &script]),
        ("alacritty", vec!["-e", "bash", &script]),
        ("xterm", vec!["-e", "bash", &script]),
    ];
    for (term, args) in attempts {
        if quiet(term).args(&args).spawn().is_ok() {
            return Ok(());
        }
    }
    Err(anyhow!(
        "nenhum terminal encontrado; rode em um terminal: bash {script}"
    ))
}

fn spawn_shell(cmd: &str) -> Result<()> {
    #[cfg(windows)]
    let r = quiet("cmd").args(["/c", cmd]).spawn();
    #[cfg(not(windows))]
    let r = quiet("sh").args(["-c", cmd]).spawn();
    r.map(|_| ()).map_err(|e| anyhow!("SATOFRE_AGENT_CMD falhou: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caminho_wsl() {
        assert_eq!(
            to_wsl_path(Path::new(r"C:\Users\x\AppData\Local\Temp\a.sh")).as_deref(),
            Some("/mnt/c/Users/x/AppData/Local/Temp/a.sh")
        );
        assert_eq!(to_wsl_path(Path::new("/tmp/a.sh")), None);
    }

    #[test]
    fn script_tem_mcp_e_instrucoes() {
        let s = bash_script(5200, "2026-12-19");
        assert!(s.contains("http://127.0.0.1:5200/mcp"));
        assert!(s.contains("mcp__satofre__get_accounts"));
        assert!(s.contains("Hoje é 2026-12-19"));
        assert!(!s.contains('\r'));
    }
}
