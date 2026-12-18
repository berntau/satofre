//! satofre-gui — versão com janelas e botões do satofre.
//! Usa o mesmo banco (`satofre.db` ao lado do executável) e o mesmo núcleo da TUI.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod dialogs;
mod fmt;
mod pages;
mod theme;
mod widgets;

fn usage() -> ! {
    println!("satofre-gui [--db arquivo.db] [--offline]\n\nSenha: variável SATOFRE_PASSWORD ou tela de desbloqueio.");
    std::process::exit(0)
}

/// Sem console no Windows: erros viram uma caixa de mensagem + log ao lado do executável.
fn report_fatal(msg: &str) {
    let log = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("satofre-gui-erro.log")))
        .unwrap_or_else(|| "satofre-gui-erro.log".into());
    let _ = std::fs::write(&log, format!("{}\n{msg}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S")));
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("satofre — erro")
        .set_description(format!("{msg}\n\nDetalhes salvos em {}.\nVocê ainda pode usar o satofre.exe (terminal).", log.display()))
        .show();
}

fn main() {
    std::panic::set_hook(Box::new(|info| report_fatal(&format!("falha inesperada: {info}"))));
    if let Err(e) = run() {
        report_fatal(&format!("não foi possível abrir a janela: {e}"));
        std::process::exit(1);
    }
}

fn run() -> eframe::Result<()> {
    let mut db_path: Option<String> = None;
    let mut offline = std::env::var("SATOFRE_OFFLINE").is_ok_and(|v| v == "1");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--db" => db_path = args.next(),
            "--offline" => offline = true,
            "-h" | "--help" => usage(),
            _ => {}
        }
    }
    let db_path = db_path.unwrap_or_else(|| satofre::service::default_db_path().to_string_lossy().to_string());
    let password = std::env::var("SATOFRE_PASSWORD").ok().filter(|p| !p.is_empty());

    let (w, h) = std::env::var("SATOFRE_GUI_SIZE")
        .ok()
        .and_then(|s| {
            let (a, b) = s.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .unwrap_or((1320.0, 840.0));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("satofre")
        .with_inner_size([w, h])
        .with_min_inner_size([960.0, 620.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "satofre",
        options,
        Box::new(move |cc| Ok(Box::new(app::SatofreApp::new(cc, db_path, password, offline)))),
    )
}

fn load_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../../assets/icon.png");
    let decoder = png::Decoder::new(std::io::Cursor::new(&bytes[..]));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .chunks(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        _ => return None,
    };
    Some(egui::IconData { rgba, width: info.width, height: info.height })
}

/// Salva uma captura da janela em PNG (SATOFRE_GUI_SHOT).
pub fn save_png(path: &str, img: &egui::ColorImage) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width() as u32, img.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    w.write_image_data(img.as_raw()).map_err(std::io::Error::other)?;
    Ok(())
}
