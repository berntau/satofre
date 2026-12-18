//! Componentes visuais reutilizáveis.

use egui::{Align, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use satofre::report::{Gauge, Tone};
use satofre::service;

use crate::app::Data;
use crate::fmt;
use crate::theme::*;

/// Moeda laranja com "B" estilizado (não depende de fonte com o glifo ₿).
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(c, size / 2.0, ACCENT);
    p.circle_stroke(c, size / 2.0 - size * 0.07, Stroke::new(size * 0.04, Color32::from_rgb(255, 196, 110)));
    let font = egui::FontId::proportional(size * 0.62);
    p.text(c + Vec2::new(0.0, size * 0.02), egui::Align2::CENTER_CENTER, "B", font, BG);
    let s = size * 0.06;
    for dx in [-0.09, 0.06] {
        let x = c.x + size * dx;
        p.line_segment([Pos2::new(x, c.y - size * 0.36), Pos2::new(x, c.y - size * 0.25)], Stroke::new(s, BG));
        p.line_segment([Pos2::new(x, c.y + size * 0.25), Pos2::new(x, c.y + size * 0.36)], Stroke::new(s, BG));
    }
}

/// Faixa de cotações no topo (direita → esquerda).
pub fn quote_strip(ui: &mut Ui, d: &Data) {
    let compact = ui.available_width() < 560.0;
    if let (Some(fx), false) = (d.fx_usd, compact) {
        ui.label(RichText::new(fmt::dec(fx, 2)).strong());
        ui.label(RichText::new("USD/BRL").small().color(MUTED));
        ui.add_space(10.0);
    }
    let usd = d.btc_usd.or_else(|| Some(d.price()? / d.fx_usd?));
    if let (Some(u), false) = (usd, compact) {
        ui.label(RichText::new(fmt::usd(u)).strong());
        ui.add_space(4.0);
    }
    if let Some(p) = d.price() {
        if let Some(chg) = satofre::report::price_change(&d.prices, 1) {
            ui.label(RichText::new(fmt::pct(chg)).color(if chg >= 0.0 { GREEN } else { RED }).strong());
        }
        ui.label(RichText::new(fmt::price_brl(p)).strong().color(TEXT));
        ui.label(RichText::new("BTC").small().color(ACCENT).strong());
    }
}

/// Título de seção com texto auxiliar à direita.
pub fn section(ui: &mut Ui, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(16.0).strong());
        if !hint.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(hint).small().color(DIM));
            });
        }
    });
}

/// Card com número grande: rótulo, valor e linha secundária.
pub fn stat(ui: &mut Ui, label: &str, value: &str, sub: &str, color: Color32) {
    card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(label).color(MUTED));
        ui.label(RichText::new(value).size(24.0).strong().color(color));
        if !sub.is_empty() {
            ui.label(RichText::new(sub).small().color(DIM));
        }
    });
}

/// Linha "rótulo ........ valor" dentro de um card.
pub fn kv(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).strong().color(color));
        });
    });
}

/// Estado vazio com orientação.
pub fn empty(ui: &mut Ui, icon: &str, title: &str, hint: &str) {
    ui.add_space(30.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(icon).size(40.0).color(DIM));
        ui.label(RichText::new(title).size(17.0).strong());
        ui.label(RichText::new(hint).color(MUTED));
    });
    ui.add_space(20.0);
}

pub fn tone_color(t: Tone) -> Color32 {
    match t {
        Tone::Good => CHEAP,
        Tone::Neutral => NEUTRAL,
        Tone::Warm => WARM,
        Tone::Bad => PRICEY,
    }
}

/// Cor da leitura de um indicador: azul = barato, rosa = caro, amarelo = aquecendo.
pub fn zone_color(zone: &str) -> Color32 {
    let z = zone.to_lowercase();
    if z.contains("longe do topo") {
        return CHEAP;
    }
    if z.contains("perto do topo") {
        return WARM;
    }
    if ["sobrevalorizado", "sobrecomprado", "topo", "aquecido", "estendido", "bolha", "ganância extrema", "elevado"]
        .iter()
        .any(|k| z.contains(k))
    {
        PRICEY
    } else if ["aquecendo", "ganância", "perto do topo"].iter().any(|k| z.contains(k)) {
        WARM
    } else if [
        "oportunidade", "acumulação", "subvalorizado", "sobrevendido", "fundo", "longe do topo", "medo",
        "barato", "drawdown profundo", "compra",
    ]
    .iter()
    .any(|k| z.contains(k))
    {
        CHEAP
    } else {
        TEXT
    }
}

/// Escala horizontal com faixas coloridas e marcador do valor.
pub fn gauge(ui: &mut Ui, g: &Gauge, width: f32) -> egui::Response {
    let h = 18.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let p = ui.painter();
    let bar = Rect::from_min_max(
        Pos2::new(rect.left(), rect.center().y - 3.0),
        Pos2::new(rect.right(), rect.center().y + 3.0),
    );
    let span = (g.max - g.min).max(f64::EPSILON);
    let mut x0 = g.min;
    for (i, (lim, tone)) in g.bands.iter().enumerate() {
        let x1 = lim.min(g.max);
        if x1 <= x0 {
            continue;
        }
        let l = bar.left() + ((x0 - g.min) / span) as f32 * bar.width();
        let r = bar.left() + ((x1 - g.min) / span) as f32 * bar.width();
        let cr = CornerRadius {
            nw: if i == 0 { 3 } else { 0 },
            sw: if i == 0 { 3 } else { 0 },
            ne: if x1 >= g.max { 3 } else { 0 },
            se: if x1 >= g.max { 3 } else { 0 },
        };
        p.rect_filled(
            Rect::from_min_max(Pos2::new(l, bar.top()), Pos2::new(r, bar.bottom())),
            cr,
            tone_color(*tone).gamma_multiply(0.55),
        );
        x0 = x1;
    }
    let frac = ((g.value - g.min) / span).clamp(0.0, 1.0) as f32;
    let x = bar.left() + frac * bar.width();
    p.circle_filled(Pos2::new(x, bar.center().y), 7.0, TEXT);
    p.circle_stroke(Pos2::new(x, bar.center().y), 7.0, Stroke::new(2.0, BG));
    resp
}

/// Seletor de mês: ‹ dezembro de 2026 › (com botão "hoje").
pub fn month_picker(ui: &mut Ui, month: &mut String) -> bool {
    let mut changed = false;
    ui.allocate_ui_with_layout(egui::vec2(300.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
        if ui.button("‹").on_hover_text("mês anterior").clicked() {
            *month = service::shift_month(month, -1);
            changed = true;
        }
        ui.label(RichText::new(fmt::month_long(month)).strong());
        if ui.button("›").on_hover_text("próximo mês").clicked() {
            *month = service::shift_month(month, 1);
            changed = true;
        }
        let now = chrono::Local::now().format("%Y-%m").to_string();
        if *month != now && ui.small_button("hoje").clicked() {
            *month = now;
            changed = true;
        }
    });
    changed
}

/// Pílula/abas horizontais; devolve o índice clicado.
pub fn tabs(ui: &mut Ui, labels: &[&str], selected: usize) -> Option<usize> {
    let mut out = None;
    ui.horizontal(|ui| {
        for (i, l) in labels.iter().enumerate() {
            let sel = i == selected;
            let b = egui::Button::new(RichText::new(*l).color(if sel { BG } else { MUTED }).strong())
                .fill(if sel { ACCENT } else { PANEL })
                .stroke(Stroke::new(1.0, if sel { ACCENT } else { BORDER }))
                .corner_radius(16);
            if ui.add(b).clicked() {
                out = Some(i);
            }
        }
    });
    out
}

/// Área rolável da página com folga à direita para a barra de rolagem.
pub fn page_scroll(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 14, top: 0, bottom: 8 }).show(ui, |ui| {
            add(ui);
        });
    });
}
