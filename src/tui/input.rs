use anyhow::Result;
use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use super::*;
use super::actions::{backup_form, restore_form};

pub(super) fn rect_contains(r: &Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

pub(super) fn home_items_len() -> usize {
    10
}

/// Executa a ação de um item da tela inicial. Retorna true se deve sair.
pub(super) fn activate_home_item(app: &mut App, idx: usize) -> bool {
    match idx {
        0..=5 => {
            app.open_tab(idx);
            false
        }
        6 => {
            app.mode = backup_form(&app.db_path);
            false
        }
        7 => {
            app.mode = restore_form();
            false
        }
        8 => {
            app.show_help = true;
            app.help_scroll = 0;
            false
        }
        _ => true,
    }
}

pub(super) fn handle_mouse(app: &mut App, m: MouseEvent) -> Result<bool> {
    if app.show_help {
        match m.kind {
            MouseEventKind::ScrollDown => {
                app.help_scroll = app.help_scroll.saturating_add(2);
            }
            MouseEventKind::ScrollUp => {
                app.help_scroll = app.help_scroll.saturating_sub(2);
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.home && matches!(app.mode, Mode::Normal) {
        let n = home_items_len();
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(i) = app
                    .home_hits
                    .iter()
                    .position(|r| rect_contains(r, m.column, m.row))
                {
                    app.home_sel = i;
                    return Ok(activate_home_item(app, i));
                }
            }
            MouseEventKind::ScrollDown => {
                app.home_sel = (app.home_sel + 1) % n;
            }
            MouseEventKind::ScrollUp => {
                app.home_sel = (app.home_sel + n - 1) % n;
            }
            _ => {}
        }
        return Ok(false);
    }
    if !matches!(app.mode, Mode::Normal) {
        return Ok(false);
    }
    match m.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(r) = app.home_hit {
                if rect_contains(&r, m.column, m.row) {
                    app.go_home();
                    return Ok(false);
                }
            }
            if let Some(i) = app
                .tab_hits
                .iter()
                .position(|r| rect_contains(r, m.column, m.row))
            {
                app.open_tab(i);
                return Ok(false);
            }
            if let Some(i) = app
                .page_hits
                .iter()
                .position(|r| rect_contains(r, m.column, m.row))
            {
                app.report_page = i;
                app.focus = Focus::Main;
                return Ok(false);
            }
            if let Some(area) = app.list_area {
                // linha 0 é a borda superior, linha 1 é o cabeçalho da tabela
                let top = area.y + 2;
                let bottom = area.y + area.height.saturating_sub(1);
                if m.row >= top && m.row < bottom {
                    let idx = app.offset + (m.row - top) as usize;
                    if idx < app.len() {
                        app.sel = idx;
                        app.focus = Focus::Main;
                    }
                }
            }
        }
        MouseEventKind::ScrollDown => {
            if app.tab <= 4 {
                app.focus = Focus::Main;
                app.move_sel(3);
            }
        }
        MouseEventKind::ScrollUp => {
            if app.tab <= 4 {
                app.focus = Focus::Main;
                app.move_sel(-3);
            }
        }
        _ => {}
    }
    Ok(false)
}

/// Teclas com foco no menu lateral. Retorna true para sair.
pub(crate) fn handle_sidebar_key(app: &mut App, code: KeyCode) -> Result<bool> {
    match code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('?') => {
            app.show_help = true;
            app.help_scroll = 0;
        }
        KeyCode::Char('o') => {
            app.hide_values = !app.hide_values;
            app.message = Some(
                if app.hide_values { "valores ocultos" } else { "valores visíveis" }.into(),
            );
        }
        KeyCode::Char('m') => toggle_mcp(app),
        KeyCode::Char('A') => open_agent(app),
        KeyCode::Char('b') => app.mode = backup_form(&app.db_path),
        KeyCode::Char('i') => app.mode = restore_form(),
        KeyCode::Char('r') => {
            app.reload()?;
            app.message = Some("recarregado".into());
        }
        KeyCode::Char('0') => app.go_home(),
        KeyCode::Char(c @ '1'..='6') => {
            app.open_tab((c as u8 - b'1') as usize);
        }
        // menu lateral: 0=Início, 1..6=abas
        KeyCode::Down | KeyCode::Char('j') => {
            let cur = app.tab + 1;
            if cur < 6 {
                app.home = false;
                app.set_tab(cur);
                app.focus = Focus::Sidebar;
            } else {
                app.go_home();
            }
        }
        KeyCode::Up | KeyCode::Char('k') => {
            let cur = app.tab + 1;
            if cur > 1 {
                app.home = false;
                app.set_tab(cur - 2);
                app.focus = Focus::Sidebar;
            } else {
                app.go_home();
            }
        }
        KeyCode::Home | KeyCode::Char('g') => app.go_home(),
        KeyCode::End | KeyCode::Char('G') => {
            app.home = false;
            app.set_tab(5);
            app.focus = Focus::Sidebar;
        }
        KeyCode::Enter
        | KeyCode::Right
        | KeyCode::Char('l')
        | KeyCode::Tab
        | KeyCode::BackTab
        | KeyCode::Esc => {
            app.focus = Focus::Main;
        }
        _ => {}
    }
    Ok(false)
}

pub(crate) fn handle_home_key(app: &mut App, code: KeyCode) -> Result<bool> {
    let n = home_items_len();
    match code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('?') => {
            app.show_help = true;
            app.help_scroll = 0;
        }
        KeyCode::Char('o') => {
            app.hide_values = !app.hide_values;
        }
        KeyCode::Char('m') => toggle_mcp(app),
        KeyCode::Char('A') => open_agent(app),
        KeyCode::Char('b') => {
            app.home_sel = 6;
            app.mode = backup_form(&app.db_path);
        }
        KeyCode::Char('i') => {
            app.home_sel = 7;
            app.mode = restore_form();
        }
        KeyCode::Char('r') => {
            app.reload()?;
        }
        KeyCode::Char('0') => {}
        KeyCode::Char(c @ '1'..='6') => {
            app.open_tab((c as u8 - b'1') as usize);
        }
        KeyCode::Down | KeyCode::Char('j') => app.home_sel = (app.home_sel + 1) % n,
        KeyCode::Up | KeyCode::Char('k') => app.home_sel = (app.home_sel + n - 1) % n,
        KeyCode::Home | KeyCode::Char('g') => app.home_sel = 0,
        KeyCode::End | KeyCode::Char('G') => app.home_sel = n - 1,
        KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
            return Ok(activate_home_item(app, app.home_sel));
        }
        _ => {}
    }
    Ok(false)
}

