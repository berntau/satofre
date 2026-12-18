//! Configurações: banco, backup, CSV, dados de mercado, MCP e sobre.

use egui::{RichText, Ui};
use satofre::{db, import, market};

use crate::app::SatofreApp;
use crate::dialogs::{self, Dialog};
use crate::theme::*;
use crate::widgets;

enum Act {
    Backup,
    Restore,
    ImportCsv,
    ExportCsv,
    Offline(bool),
    Update,
    Mcp,
    OpenFolder,
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let Some(conn) = &app.conn else { return };
    let encrypted = db::is_encrypted_file(&app.db_path);
    let size = std::fs::metadata(&app.db_path).map(|m| m.len()).unwrap_or(0);
    let cache = market::all_rows(conn);
    let mut act: Option<Act> = None;
    let mut offline = app.offline;

    widgets::page_scroll(ui, "page", |ui| {
        ui.columns(2, |c| {
            card().show(&mut c[0], |ui| {
                ui.set_min_width(ui.available_width());
                widgets::section(ui, "Banco de dados", "");
                ui.label(RichText::new("Arquivo").color(MUTED));
                ui.add(egui::Label::new(RichText::new(&app.db_path).monospace().small()).wrap());
                widgets::kv(ui, "Tamanho", &format!("{:.1} KB", size as f64 / 1024.0).replace('.', ","), TEXT);
                widgets::kv(
                    ui,
                    "Criptografia",
                    if encrypted { "SQLCipher (com senha) ✓" } else { "sem senha" },
                    if encrypted { GREEN } else { WARM },
                );
                if !encrypted {
                    ui.label(RichText::new("Para proteger com senha, feche o app e rode no terminal: satofre encrypt").small().color(DIM));
                }
                if ui.button("Abrir pasta do banco").clicked() {
                    act = Some(Act::OpenFolder);
                }
                ui.label(RichText::new("A TUI (satofre.exe) e esta janela usam o mesmo arquivo e podem ficar abertas juntas.").small().color(DIM));
            });
            card().show(&mut c[1], |ui| {
                ui.set_min_width(ui.available_width());
                widgets::section(ui, "Backup e importação", "");
                ui.label(RichText::new("Backup criptografado (.satofre) para levar a outro PC ou guardar no pendrive.").color(MUTED));
                ui.horizontal(|ui| {
                    if ui.add(primary("⇧ Exportar backup")).clicked() {
                        act = Some(Act::Backup);
                    }
                    if ui.button("⇩ Importar backup").clicked() {
                        act = Some(Act::Restore);
                    }
                });
                ui.separator();
                ui.label(RichText::new("Planilha CSV (formato Valt ou satofre).").color(MUTED));
                ui.horizontal(|ui| {
                    if ui.button("Importar CSV…").clicked() {
                        act = Some(Act::ImportCsv);
                    }
                    if ui.button("Exportar transações em CSV…").clicked() {
                        act = Some(Act::ExportCsv);
                    }
                });
            });
        });
        ui.add_space(4.0);
        ui.columns(2, |c| {
            card().show(&mut c[0], |ui| {
                ui.set_min_width(ui.available_width());
                widgets::section(ui, "Dados de mercado", "");
                if ui.checkbox(&mut offline, "Modo offline (não buscar cotações na internet)").changed() {
                    act = Some(Act::Offline(offline));
                }
                ui.label(RichText::new("Atualiza sozinho ao abrir e a cada 15 min. Só faz consultas públicas; nenhum dado seu é enviado.").small().color(DIM));
                if ui.add_enabled(!offline && !app.market_busy(), egui::Button::new("⟳ Atualizar agora")).clicked() {
                    act = Some(Act::Update);
                }
                ui.add_space(4.0);
                egui::Grid::new("sources").num_columns(3).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                    for (k, label) in [
                        ("btc_brl", "Preço BTC/BRL"),
                        ("btc_usd", "Preço BTC/USD"),
                        ("history", "Histórico diário"),
                        ("usd_brl", "Câmbio USD"),
                        ("mayer", "Mayer Multiple"),
                        ("rainbow", "Rainbow Chart"),
                        ("fear_greed", "Medo & Ganância"),
                        ("dominance", "Dominância"),
                    ] {
                        let row = cache.iter().find(|r| r.0 == k);
                        ui.label(label);
                        ui.label(RichText::new(row.map(|r| r.1.source.clone()).unwrap_or("—".into())).color(MUTED));
                        ui.label(RichText::new(row.map(|r| market::ago(&r.1.fetched_at)).unwrap_or("nunca".into())).color(DIM));
                        ui.end_row();
                    }
                });
                if let Some((_, l)) = cache.iter().find(|r| r.0 == "last_update") {
                    if !l.extra.is_empty() {
                        ui.label(RichText::new(format!("avisos da última busca: {}", l.extra)).small().color(WARM));
                    }
                }
            });
            card().show(&mut c[1], |ui| {
                ui.set_min_width(ui.available_width());
                widgets::section(ui, "Servidor MCP (IA local)", "");
                ui.label(RichText::new("Permite que uma IA (ex.: Claude Desktop) leia e lance seus dados pelo endereço local.").color(MUTED));
                let on = app.mcp.is_some();
                ui.horizontal(|ui| {
                    let b = if on { danger("Desligar MCP") } else { primary("Ligar MCP") };
                    if ui.add(b).clicked() {
                        act = Some(Act::Mcp);
                    }
                    ui.label(
                        RichText::new(if on { format!("● ouvindo em http://127.0.0.1:{}/mcp", app.mcp_port) } else { "○ desligado".into() })
                            .color(if on { GREEN } else { DIM }),
                    );
                });
                ui.label(RichText::new("claude_desktop_config.json:").small().color(DIM));
                let snippet = format!(
                    "{{\n  \"mcpServers\": {{\n    \"satofre\": {{\n      \"command\": \"npx\",\n      \"args\": [\"mcp-remote\", \"http://localhost:{}/mcp\"]\n    }}\n  }}\n}}",
                    app.mcp_port
                );
                egui::Frame::new().fill(BG).corner_radius(8).inner_margin(10).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let shown: String = snippet
                        .lines()
                        .map(|l| {
                            let n = l.len() - l.trim_start().len();
                            format!("{}{}", "\u{a0}".repeat(n), l.trim_start())
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.add(egui::Label::new(RichText::new(shown).monospace().small()).wrap());
                });
                if ui.small_button("copiar configuração").clicked() {
                    ui.ctx().copy_text(snippet.clone());
                }
            });
        });
        ui.add_space(4.0);
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::logo(ui, 36.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("satofre {}", env!("CARGO_PKG_VERSION"))).strong());
                    ui.label(RichText::new("Finanças pessoais em sats · local, sem nuvem, sem conta, sem telemetria · licença MIT").color(MUTED));
                });
            });
        });
    });

    match act {
        Some(Act::Backup) => app.dialog = dialogs::backup_dialog(app),
        Some(Act::Restore) => app.dialog = Dialog::Restore { file: String::new(), password: String::new(), err: None },
        Some(Act::ImportCsv) => {
            if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).pick_file() {
                let path = p.to_string_lossy().to_string();
                let r = app.conn.as_mut().map(|c| import::import_csv(c, &path));
                match r {
                    Some(Ok((n, skipped))) => {
                        app.reload();
                        app.notify(format!("{n} transações importadas ({skipped} ignoradas)"));
                    }
                    Some(Err(e)) => app.notify_err(format!("importação: {e}")),
                    None => {}
                }
            }
        }
        Some(Act::ExportCsv) => {
            if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name("satofre-transacoes.csv").save_file() {
                let path = p.to_string_lossy().to_string();
                if let Some(c) = &app.conn {
                    match import::export_csv(c, &path) {
                        Ok(n) => app.notify(format!("{n} transações exportadas para {path}")),
                        Err(e) => app.notify_err(format!("exportação: {e}")),
                    }
                }
            }
        }
        Some(Act::Offline(v)) => {
            app.set_offline(v);
            app.notify(if v { "modo offline ligado" } else { "busca de mercado ligada" });
        }
        Some(Act::Update) => app.start_market_update(true),
        Some(Act::Mcp) => app.toggle_mcp(),
        Some(Act::OpenFolder) => {
            let dir = std::path::Path::new(&app.db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let dir = if dir.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { dir };
            #[cfg(windows)]
            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(&dir).spawn();
            #[cfg(all(unix, not(target_os = "macos")))]
            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
        }
        None => {}
    }
}
