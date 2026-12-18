//! Indicadores do mercado BTC: veredito geral, cotações, cards com escala e gráfico do preço.

use egui::{Color32, RichText, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use satofre::report::{self, IndicatorInfo};

use crate::app::SatofreApp;
use crate::theme::*;
use crate::{fmt, widgets};

/// Nome amigável em português + explicação curta.
fn friendly(name: &str) -> (&'static str, &'static str) {
    match name {
        "Mayer Multiple" => ("Múltiplo de Mayer", "Preço dividido pela média dos últimos 200 dias. Abaixo de 0,8 o BTC está barato em relação à própria história; acima de 2,4, caro."),
        "Rainbow Chart" => ("Arco-íris (Rainbow)", "Faixas coloridas sobre a curva de crescimento de longo prazo do BTC: das azuis (liquidação, compra) às vermelhas (bolha)."),
        "Medo & Ganância" => ("Medo & Ganância", "Humor do mercado de 0 a 100. Medo extremo costuma ser oportunidade; ganância extrema, cautela."),
        "Dominância BTC" => ("Dominância do BTC", "Quanto do valor de todo o mercado cripto está no bitcoin. Não indica caro/barato — mostra o apetite por altcoins."),
        "200W MA Multiple" => ("Média de 200 semanas", "Preço dividido pela média de ~4 anos. Perto de 1x historicamente marcou fundos de ciclo."),
        "RSI mensal (14M)" => ("Força relativa mensal (RSI)", "Mede se as altas recentes foram fortes demais (sobrecomprado ≥ 75) ou fracas (sobrevendido ≤ 45)."),
        "Pi Cycle Top" => ("Pi Cycle (topo de ciclo)", "Compara duas médias móveis; quando chega a 1,00 historicamente coincidiu com topos de ciclo."),
        "Power Law" => ("Lei de potência", "Distância do preço até a curva de crescimento de longo prazo do BTC (modelo de potência no tempo)."),
        "BTC ATH Drawdown" => ("Distância do topo (ATH)", "Quanto o preço está abaixo da máxima histórica e há quantos dias o topo foi feito."),
        "Puell Multiple" => ("Múltiplo de Puell (mineradores)", "Receita diária dos mineradores comparada à média do ano. Baixo = mineradores apertados, historicamente zona de fundo."),
        _ => ("", ""),
    }
}

pub fn display_name(name: &str) -> String {
    let (f, _) = friendly(name);
    if f.is_empty() { name.to_string() } else { f.to_string() }
}

/// Veredito: quantos indicadores dizem barato / neutro / caro.
pub fn verdict(inds: &[IndicatorInfo]) -> (String, Color32, String) {
    let (mut cheap, mut neutral, mut hot, mut n) = (0, 0, 0, 0);
    for i in inds.iter().filter(|i| i.available && i.name != "Dominância BTC") {
        n += 1;
        let c = widgets::zone_color(&i.zone);
        if c == CHEAP {
            cheap += 1;
        } else if c == PRICEY || c == WARM {
            hot += 1;
        } else {
            neutral += 1;
        }
    }
    if n == 0 {
        return ("sem dados — atualize o mercado".into(), DIM, String::new());
    }
    let detail = format!("{cheap} barato · {neutral} neutro · {hot} caro/aquecido");
    if cheap * 2 > n {
        (format!("{cheap} de {n} indicadores: zona barata"), CHEAP, detail)
    } else if hot * 2 > n {
        (format!("{hot} de {n} indicadores: mercado caro/aquecido"), PRICEY, detail)
    } else {
        (format!("sinais mistos ({n} indicadores)"), TEXT, detail)
    }
}

pub fn ui(app: &mut SatofreApp, ui: &mut Ui) {
    let Some(d) = &app.data else { return };
    let busy = app.market_busy();
    let offline = app.offline;
    let mut sel = app.ind_sel.min(d.indicators.len().saturating_sub(1));
    let mut chart_days = app.chart_days;
    let mut refresh = false;

    widgets::page_scroll(ui, "page", |ui| {
        // ---- veredito + cotações
        ui.columns(2, |c| {
            let (title, color, detail) = verdict(&d.indicators);
            card().show(&mut c[0], |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Leitura geral").color(MUTED));
                ui.label(RichText::new(title).size(22.0).strong().color(color));
                ui.label(RichText::new(detail).color(MUTED));
                ui.label(
                    RichText::new("Indicadores são termômetros históricos, não garantia. Azul = barato · cinza = neutro · amarelo/rosa = caro.")
                        .small()
                        .color(DIM),
                );
            });
            card().show(&mut c[1], |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Bitcoin agora").color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(!busy && !offline, egui::Button::new(if busy { "atualizando…" } else { "⟳ atualizar" }).small()).clicked() {
                            refresh = true;
                        }
                        let upd = match &d.last_update {
                            Some(l) if l.is_stale() => RichText::new(format!("DESATUALIZADO · {}", satofre::market::ago(&l.fetched_at))).color(WARM),
                            Some(l) => RichText::new(format!("atualizado {}", satofre::market::ago(&l.fetched_at))).color(DIM),
                            None => RichText::new("sem dados online").color(WARM),
                        };
                        ui.label(upd.small());
                    });
                });
                ui.horizontal(|ui| {
                    if let Some(p) = d.price() {
                        ui.label(RichText::new(fmt::price_brl(p)).size(24.0).strong());
                    }
                    let usd = d.btc_usd.or_else(|| Some(d.price()? / d.fx_usd?));
                    if let Some(u) = usd {
                        ui.label(RichText::new(fmt::usd(u)).size(16.0).color(MUTED));
                    }
                });
                ui.horizontal(|ui| {
                    for (l, days) in [("24h", 1), ("7d", 7), ("30d", 30), ("1 ano", 365)] {
                        ui.label(RichText::new(l).small().color(DIM));
                        match report::price_change(&d.prices, days) {
                            Some(v) => ui.label(RichText::new(fmt::pct(v)).strong().color(if v >= 0.0 { GREEN } else { RED })),
                            None => ui.label(RichText::new("—").color(DIM)),
                        };
                        ui.add_space(6.0);
                    }
                });
                let src = if d.live_source.is_empty() { "preços cadastrados".into() } else { d.live_source.clone() };
                ui.label(RichText::new(format!("fonte: {src} · {} dias de histórico", d.prices.len())).small().color(DIM));
            });
        });
        ui.add_space(4.0);

        // ---- cards dos indicadores
        let cols = ((ui.available_width() / 330.0).floor() as usize).clamp(2, 4);
        for (ci, chunk) in d.indicators.chunks(cols).enumerate() {
            ui.columns(cols, |c| {
                for (i, ind) in chunk.iter().enumerate() {
                    let idx = ci * cols + i;
                    let selected = idx == sel;
                    let frame = card().stroke(egui::Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { ACCENT } else { BORDER }));
                    let r = frame
                        .show(&mut c[i], |ui| {
                            ui.set_min_width(ui.available_width());
                            let (fname, _) = friendly(ind.name);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(if fname.is_empty() { ind.name } else { fname }).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let src = if ind.source == "local" { "calculado".to_string() } else { ind.source.replace(".com", "") };
                                    ui.label(RichText::new(src).small().color(if ind.stale && ind.source != "local" { WARM } else { DIM }));
                                });
                            });
                            let col = if ind.available { widgets::zone_color(&ind.zone) } else { DIM };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(ind.value.replace('.', ",")).size(24.0).strong().color(col));
                                ui.label(RichText::new(&ind.zone).color(col));
                            });
                            match &ind.gauge {
                                Some(g) => {
                                    let w = ui.available_width();
                                    widgets::gauge(ui, g, w);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&g.labels.0).small().color(DIM));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(RichText::new(&g.labels.1).small().color(DIM));
                                        });
                                    });
                                }
                                None => {
                                    ui.label(RichText::new(&ind.detail).small().color(DIM));
                                }
                            }
                        })
                        .response;
                    if r.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        sel = idx;
                    }
                }
            });
        }

        // ---- detalhe
        if let Some(ind) = d.indicators.get(sel) {
            let (fname, what) = friendly(ind.name);
            card().fill(PANEL_HI).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if fname.is_empty() { ind.name } else { fname }).size(16.0).strong());
                    ui.label(RichText::new(format!("({})", ind.name)).small().color(DIM));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let s = if ind.source == "local" {
                            "calculado da série diária de preços".to_string()
                        } else {
                            format!("fonte {} · {}", ind.source, ind.age)
                        };
                        ui.label(RichText::new(s).small().color(DIM));
                    });
                });
                if !what.is_empty() {
                    ui.label(RichText::new(what).color(MUTED));
                }
                ui.label(RichText::new(&ind.detail).small().color(DIM));
            });
        }

        // ---- gráfico do preço
        card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Preço do BTC em reais").size(16.0).strong());
                ui.label(RichText::new("— preço").color(ACCENT));
                ui.label(RichText::new("— média 200 dias").color(BLUE));
                ui.label(RichText::new("— média 200 semanas").color(PURPLE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (v, l) in [(0usize, "tudo"), (1460, "4a"), (730, "2a"), (365, "1a"), (90, "90d")] {
                        if ui.selectable_label(chart_days == v, l).clicked() {
                            chart_days = v;
                        }
                    }
                });
            });
            price_chart(ui, &d.prices, chart_days);
        });
    });

    app.ind_sel = sel;
    app.chart_days = chart_days;
    if refresh {
        app.start_market_update(true);
    }
}

fn price_chart(ui: &mut Ui, rows: &[(chrono::NaiveDate, f64)], days: usize) {
    if rows.len() < 2 {
        widgets::empty(ui, "◔", "Sem histórico de preços", "Clique em “atualizar” para baixar o histórico diário (Binance, desde 2020).");
        return;
    }
    let s200 = report::sma_series(rows, 200);
    let s1400 = report::sma_series(rows, 1400);
    let start = if days == 0 { 0 } else { rows.len().saturating_sub(days) };
    let dates: Vec<String> = rows[start..].iter().map(|r| r.0.format("%d/%m/%y").to_string()).collect();
    let price: Vec<[f64; 2]> = rows[start..].iter().enumerate().map(|(i, r)| [i as f64, r.1]).collect();
    let ma = |s: &[Option<f64>]| -> Vec<[f64; 2]> {
        s[start..].iter().enumerate().filter_map(|(i, v)| v.map(|v| [i as f64, v])).collect()
    };
    let (m200, m1400) = (ma(&s200), ma(&s1400));
    let d2 = dates.clone();
    Plot::new("btcprice")
        .height(320.0)
        .allow_scroll(false)
        .legend(Legend::default())
        .x_axis_formatter(move |g, _| d2.get(g.value.round().max(0.0) as usize).cloned().unwrap_or_default())
        .y_axis_formatter(|g, _| fmt::axis_brl(g.value))
        .label_formatter(move |pos| match pos {
            egui_plot::HoverPosition::NearDataPoint { plot_name, position, .. } => Some(format!(
                "{}\n{}: {}",
                dates.get(position.x.round() as usize).cloned().unwrap_or_default(),
                plot_name,
                fmt::price_brl(position.y)
            )),
            _ => None,
        })
        .show(ui, |p| {
            if !m1400.is_empty() {
                p.line(Line::new("média 200 semanas", PlotPoints::from(m1400)).color(PURPLE).width(1.5));
            }
            if !m200.is_empty() {
                p.line(Line::new("média 200 dias", PlotPoints::from(m200)).color(BLUE).width(1.5));
            }
            p.line(Line::new("preço", PlotPoints::from(price)).color(ACCENT).width(2.0));
        });
}
