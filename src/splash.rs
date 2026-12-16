use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::{Frame, Terminal};
use std::io;
use std::time::{Duration, Instant};

const BG: Color = Color::Rgb(13, 17, 23);
const ACCENT: Color = Color::Rgb(247, 147, 26);
const SHINE: Color = Color::Rgb(255, 201, 102);
const BORDER: Color = Color::Rgb(48, 54, 61);
const MUTED: Color = Color::Rgb(139, 148, 158);
const TEXT: Color = Color::Rgb(230, 237, 243);

const COIN_W: usize = 30;
const COIN_H_CELLS: usize = 15;
const COIN_PX_H: usize = COIN_H_CELLS * 2;

// ₿ estilizado em pixels (11 x 13) desenhado dentro da moeda
const GLYPH_W: usize = 11;
const GLYPH_H: usize = 13;
const GLYPH: [&str; GLYPH_H] = [
    "...#..#....",
    "...#..#....",
    "##########.",
    ".##.....##.",
    ".##.....##.",
    ".##.....##.",
    ".########..",
    ".##.....##.",
    ".##.....##.",
    ".##.....##.",
    ".########..",
    "...#..#....",
    "...#..#....",
];

fn coin_pixel(x: usize, y: usize, progress: f64, shine: f64) -> Option<Color> {
    let cx = COIN_W as f64 / 2.0 - 0.5;
    let cy = COIN_PX_H as f64 / 2.0 - 0.5;
    let r = COIN_W as f64 / 2.0 - 0.7;
    let dx = x as f64 - cx;
    let dy = y as f64 - cy;
    let d = (dx * dx + dy * dy).sqrt();
    if d > r {
        return None;
    }
    let fill_edge = (1.0 - progress) * COIN_PX_H as f64;
    let filled = (y as f64) >= fill_edge;
    let ring = d > r - 1.25;

    let gx = x as isize - ((COIN_W - GLYPH_W) / 2) as isize;
    let gy = y as isize - ((COIN_PX_H - GLYPH_H) / 2) as isize;
    let in_glyph = gy >= 0
        && gy < GLYPH_H as isize
        && gx >= 0
        && gx < GLYPH_W as isize
        && GLYPH[gy as usize].as_bytes()[gx as usize] == b'#';
    if in_glyph && d < r - 2.0 {
        return Some(if filled { BG } else { Color::Rgb(44, 52, 63) });
    }
    if ring {
        return Some(if filled { ACCENT } else { BORDER });
    }
    if !filled {
        return Some(Color::Rgb(22, 27, 34));
    }
    let band = (dx + dy * 0.45) - shine;
    if band.abs() < 1.6 {
        Some(SHINE)
    } else {
        Some(ACCENT)
    }
}

fn coin_lines(progress: f64, shine: f64) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = Vec::with_capacity(COIN_H_CELLS);
    for row in 0..COIN_H_CELLS {
        let mut spans: Vec<Span<'static>> = Vec::with_capacity(COIN_W);
        for col in 0..COIN_W {
            let top = coin_pixel(col, row * 2, progress, shine);
            let bot = coin_pixel(col, row * 2 + 1, progress, shine);
            let span = match (top, bot) {
                (None, None) => Span::raw(" "),
                (Some(t), Some(b)) => Span::styled(
                    "▀",
                    Style::default().fg(t).bg(b),
                ),
                (Some(t), None) => Span::styled(
                    "▀",
                    Style::default().fg(t).bg(BG),
                ),
                (None, Some(b)) => Span::styled(
                    "▄",
                    Style::default().fg(b).bg(BG),
                ),
            };
            spans.push(span);
        }
        lines.push(Line::from(spans));
    }
    lines
}

fn draw_frame(f: &mut Frame, progress: f64, shine: f64) {
    let area = f.area();
    f.render_widget(
        Block::default().style(Style::default().bg(BG).fg(TEXT)),
        area,
    );

    let mut lines: Vec<Line> = coin_lines(progress, shine);
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            "₿ ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "satofre",
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(Span::styled(
        "abrindo o cofre com segurança…",
        Style::default().fg(MUTED),
    )));
    lines.push(Line::from(""));

    let bar_w = 30usize;
    let pct = (progress.clamp(0.0, 1.0) * 100.0).round() as usize;
    let filled = (pct * bar_w / 100).min(bar_w);
    lines.push(Line::from(vec![
        Span::styled(
            "█".repeat(filled),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled("░".repeat(bar_w - filled), Style::default().fg(BORDER)),
        Span::styled(format!(" {pct:>3}%"), Style::default().fg(MUTED)),
    ]));

    let block_h = lines.len() as u16;
    let v = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(block_h),
        Constraint::Min(0),
    ])
    .split(area);
    f.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        v[1],
    );
    // dica discreta no rodapé (qualquer tecla pula a animação)
    let hint_area = ratatui::layout::Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1,
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "pressione qualquer tecla para pular",
            Style::default().fg(Color::Rgb(58, 64, 72)),
        )))
        .alignment(Alignment::Center),
        hint_area,
    );
}

/// Animação de abertura do cofre: moeda de BTC carregando lentamente (≈2 s).
/// Qualquer tecla pula; ao voltar, o terminal é restaurado para pedir a senha.
pub fn play() -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    let enter = execute!(
        stdout,
        EnterAlternateScreen,
        crossterm::cursor::Hide,
        SetTitle("satofre")
    );
    if let Err(e) = enter {
        let _ = disable_raw_mode();
        return Err(e.into());
    }
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run(&mut terminal);

    let _ = execute!(
        terminal.backend_mut(),
        crossterm::cursor::Show,
        LeaveAlternateScreen
    );
    let _ = terminal.show_cursor();
    let _ = disable_raw_mode();
    res
}

fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<()> {
    let start = Instant::now();
    let load_ms = 1750u64;
    let hold_ms = 300u64;
    loop {
        let t = start.elapsed().as_millis() as u64;
        let raw = (t.min(load_ms) as f64) / load_ms as f64;
        // suave no início e no fim (ease-in-out), para a moeda "carregar devagar"
        let progress = raw * raw * (3.0 - 2.0 * raw);
        let shine_phase = (t % 900) as f64 / 900.0;
        let shine = -18.0 + shine_phase * 36.0;
        terminal.draw(|f| draw_frame(f, progress, shine))?;
        if t >= load_ms + hold_ms {
            break;
        }
        if event::poll(Duration::from_millis(14))? {
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => break,
                _ => {}
            }
        }
    }
    Ok(())
}
