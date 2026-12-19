use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use crate::db;
use crate::tui::*;
use super::actions::*;
use super::format::*;
use super::input::{handle_home_key, handle_sidebar_key};

pub(super) fn handle_key(app: &mut App, k: KeyEvent) -> Result<bool> {
    // Ctrl+C sai de qualquer tela (inclusive formulários e busca)
    if k.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(k.code, KeyCode::Char('c') | KeyCode::Char('C'))
    {
        return Ok(true);
    }
    // Overlay de ajuda: só ?/Esc/q/Enter fecham; j/k/PgUp/PgDn rolam
    if app.show_help {
        match k.code {
            KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => {
                app.show_help = false;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.help_scroll = app.help_scroll.saturating_add(1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.help_scroll = app.help_scroll.saturating_sub(1);
            }
            KeyCode::PageDown => {
                app.help_scroll = app.help_scroll.saturating_add(8);
            }
            KeyCode::PageUp => {
                app.help_scroll = app.help_scroll.saturating_sub(8);
            }
            KeyCode::Home => app.help_scroll = 0,
            KeyCode::End => app.help_scroll = app.help_scroll.saturating_add(999),
            _ => {}
        }
        return Ok(false);
    }
    if app.home && matches!(app.mode, Mode::Normal) {
        return handle_home_key(app, k.code);
    }
    let mode = std::mem::replace(&mut app.mode, Mode::Normal);
    match mode {
        Mode::Normal => {
            if app.sidebar_visible && app.focus == Focus::Sidebar {
                let quit = handle_sidebar_key(app, k.code)?;
                app.mode = Mode::Normal;
                return Ok(quit);
            }
            let mut next = Mode::Normal;
            let mut quit = false;
            match k.code {
                KeyCode::Char('q') => quit = true,
                KeyCode::Char('m') => {
                    toggle_mcp(app);
                }
                KeyCode::Char('A') => open_agent(app),
                KeyCode::Char('b') => next = backup_form(&app.db_path),
                KeyCode::Char('i') => next = restore_form(),
                KeyCode::Char('o') => {
                    app.hide_values = !app.hide_values;
                    app.message = Some(
                        if app.hide_values { "valores ocultos" } else { "valores visíveis" }.into(),
                    );
                }
                KeyCode::Esc => {
                    if app.tab == 4 && app.profile_open.is_some() {
                        app.profile_open = None;
                        app.prof_lines.clear();
                        app.sel = 0;
                        app.offset = 0;
                    } else if app.has_filter() {
                        app.f_account = None;
                        app.f_category = None;
                        app.f_search.clear();
                        app.apply_filters();
                        app.message = Some("filtros limpos".into());
                    } else if app.sidebar_visible {
                        app.focus = Focus::Sidebar;
                    }
                }
                KeyCode::Tab | KeyCode::BackTab if app.sidebar_visible => {
                    app.focus = Focus::Sidebar;
                }
                KeyCode::Tab => app.set_tab((app.tab + 1) % 6),
                KeyCode::BackTab => app.set_tab((app.tab + 5) % 6),
                KeyCode::Right | KeyCode::Char('l') if app.tab == 5 => {
                    if app.report_page < 5 {
                        app.report_page += 1;
                    }
                }
                KeyCode::Left | KeyCode::Char('h') if app.tab == 5 => {
                    if app.report_page > 0 {
                        app.report_page -= 1;
                    } else if app.sidebar_visible {
                        app.focus = Focus::Sidebar;
                    }
                }
                KeyCode::Left | KeyCode::Char('h') if app.tab == 4 && app.profile_open.is_some() => {
                    app.profile_open = None;
                    app.prof_lines.clear();
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Right | KeyCode::Char('l')
                    if app.tab == 4 && app.profile_open.is_some() => {}
                KeyCode::Right | KeyCode::Char('l')
                    if app.tab == 4 && app.profile_open.is_none() =>
                {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        app.set_profile_open(&p)?;
                    }
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if !app.sidebar_visible {
                        app.set_tab((app.tab + 1) % 6);
                    }
                }
                KeyCode::Left | KeyCode::Char('h') => {
                    if app.sidebar_visible {
                        app.focus = Focus::Sidebar;
                    } else {
                        app.set_tab((app.tab + 5) % 6);
                    }
                }
                KeyCode::Char('?') => {
                    app.show_help = true;
                    app.help_scroll = 0;
                }
                KeyCode::Char('g') if app.tab <= 4 => app.sel = 0,
                KeyCode::Char('G') if app.tab <= 4 => app.sel = app.len().saturating_sub(1),
                KeyCode::Char('t') if app.tab == 5 && app.report_page == 1 => {
                    const PERIODS: [usize; 4] = [6, 12, 24, 60];
                    let idx = PERIODS
                        .iter()
                        .position(|x| *x == app.evo_months)
                        .unwrap_or(2);
                    app.evo_months = PERIODS[(idx + 1) % PERIODS.len()];
                    app.message = Some(format!("período do gráfico: {} meses", app.evo_months));
                }
                KeyCode::Char('0') => app.go_home(),
                KeyCode::Char(c @ '1'..='6') => {
                    app.open_tab((c as u8 - b'1') as usize);
                }
                KeyCode::Down | KeyCode::Char('j') if app.tab == 5 && app.report_page == 5 => {
                    app.ind_sel = (app.ind_sel + 1).min(9);
                }
                KeyCode::Up | KeyCode::Char('k') if app.tab == 5 && app.report_page == 5 => {
                    app.ind_sel = app.ind_sel.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => app.move_sel(1),
                KeyCode::Up | KeyCode::Char('k') => app.move_sel(-1),
                KeyCode::PageDown if app.tab == 5 => {
                    app.report_page = (app.report_page + 1) % 6;
                }
                KeyCode::PageUp if app.tab == 5 => {
                    app.report_page = (app.report_page + 5) % 6;
                }
                KeyCode::PageDown => app.move_sel(10),
                KeyCode::PageUp => app.move_sel(-10),
                KeyCode::Home => app.sel = 0,
                KeyCode::End => app.sel = app.len().saturating_sub(1),
                KeyCode::Char('t') if app.tab == 5 && app.report_page == 5 => {
                    use super::ui::CHART_PERIODS as P;
                    let idx = P.iter().position(|x| *x == app.chart_days).unwrap_or(1);
                    app.chart_days = P[(idx + 1) % P.len()];
                    app.message = Some(match app.chart_days {
                        0 => "gráfico: todo o histórico".into(),
                        d => format!("gráfico: últimos {d} dias"),
                    });
                }
                KeyCode::Char('u') if app.tab == 5 => {
                    if app.offline {
                        app.message = Some("modo offline (--offline): busca online desativada".into());
                    } else {
                        start_market_update(app, true);
                    }
                }
                KeyCode::Char('r') => {
                    app.reload()?;
                    app.message = Some("recarregado".into());
                }
                KeyCode::Char('a') => {
                    if app.tab == 2 {
                        if app.accounts_lite.is_empty() {
                            app.message = Some("crie uma conta primeiro (tecla n)".into());
                        } else {
                            next = Mode::FixedForm(Box::new(app.new_fixed_form()));
                        }
                    } else if app.tab == 3 {
                        next = Mode::AssetForm(Box::new(app.new_asset_form()));
                    } else if app.tab == 4 {
                        if let Some(pid) = app.profile_open {
                            next = Mode::LineForm(Box::new(app.new_line_form(pid)));
                        } else {
                            next = Mode::ProfileForm(Box::new(ProfileForm {
                                editing_id: None,
                                name: String::new(),
                                error: None,
                            }));
                        }
                    } else if app.accounts_lite.is_empty() {
                        app.message = Some("crie uma conta primeiro (tecla n na aba Resumo)".into());
                    } else {
                        next = Mode::TxForm(Box::new(app.new_tx_form()));
                    }
                }
                KeyCode::Char('n') => {
                    next = Mode::AccForm(AccForm {
                        name: String::new(),
                        kind_btc: false,
                        currency: "BRL".into(),
                        focus: 0,
                        error: None,
                    });
                }
                KeyCode::Char('[') if app.tab == 4 && app.profile_open.is_some() => {
                    app.profile_year -= 1;
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char(']') if app.tab == 4 && app.profile_open.is_some() => {
                    app.profile_year += 1;
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('[') if app.tab == 5 => {
                    app.report_month = shift_month(&app.report_month, -1);
                }
                KeyCode::Char(']') if app.tab == 5 => {
                    app.report_month = shift_month(&app.report_month, 1);
                }
                KeyCode::Char('[') if app.tab == 2 => {
                    app.fixed_month = shift_month(&app.fixed_month, -1);
                    app.fixed_paid = db::fixed_paid_map(app.conn, &app.fixed_month)?;
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char(']') if app.tab == 2 => {
                    app.fixed_month = shift_month(&app.fixed_month, 1);
                    app.fixed_paid = db::fixed_paid_map(app.conn, &app.fixed_month)?;
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('e') if app.tab == 2 => {
                    if let Some(f) = app.fixed.get(app.sel).cloned() {
                        next = Mode::FixedForm(Box::new(app.fixed_form_from(&f)));
                    }
                }
                KeyCode::Char('d') if app.tab == 2 => {
                    if let Some(f) = app.fixed.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!(
                                "Despesa fixa '{}'? (lançamentos já feitos não serão apagados)",
                                trunc(&f.name, 24)
                            ),
                            action: DeleteAction::Fixed { id: f.id },
                        };
                    }
                }
                KeyCode::Char('p') | KeyCode::Enter if app.tab == 2 => {
                    if let Some(f) = app.fixed.get(app.sel).cloned() {
                        if let Some(tid) = app.fixed_paid.get(&f.id).copied() {
                            next = Mode::ConfirmDelete {
                                label: format!(
                                    "Desfazer o pagamento de '{}' em {}? (apaga o lançamento vinculado)",
                                    trunc(&f.name, 22),
                                    app.fixed_month
                                ),
                                action: DeleteAction::Unlink { tx_id: tid },
                            };
                        } else {
                            next = Mode::TxForm(Box::new(app.fixed_payment_form(&f)));
                        }
                    }
                }
                KeyCode::Char('e') | KeyCode::Char('p') if app.tab == 3 => {
                    if let Some(a) = app.assets.get(app.sel).cloned() {
                        let mut f = app.asset_form_from(&a);
                        if k.code == KeyCode::Char('p') {
                            f.focus = 3;
                        }
                        next = Mode::AssetForm(Box::new(f));
                    }
                }
                KeyCode::Char('d') if app.tab == 3 => {
                    if let Some(a) = app.assets.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!(
                                "Ativo '{}' ({:.6} × {:.2} {})?",
                                trunc(&a.name, 24),
                                a.quantity,
                                a.price,
                                a.currency
                            ),
                            action: DeleteAction::Asset { id: a.id },
                        };
                    }
                }
                KeyCode::Enter if app.tab == 4 && app.profile_open.is_none() => {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        app.set_profile_open(&p)?;
                    }
                }
                KeyCode::Char('e') if app.tab == 4 && app.profile_open.is_none() => {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        next = Mode::ProfileForm(Box::new(ProfileForm {
                            editing_id: Some(p.id),
                            name: p.name.clone(),
                            error: None,
                        }));
                    }
                }
                KeyCode::Char('d') if app.tab == 4 && app.profile_open.is_none() => {
                    if let Some(p) = app.profiles.get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!("Perfil '{}' e todas as suas linhas?", trunc(&p.name, 28)),
                            action: DeleteAction::Profile { id: p.id },
                        };
                    }
                }
                KeyCode::Char('e') if app.tab == 4 && app.profile_open.is_some() => {
                    if let Some(l) = app.lines_in_profile_year().get(app.sel).cloned() {
                        next = Mode::LineForm(Box::new(app.line_form_from(&l)));
                    }
                }
                KeyCode::Char('d') if app.tab == 4 && app.profile_open.is_some() => {
                    if let Some(l) = app.lines_in_profile_year().get(app.sel).cloned() {
                        next = Mode::ConfirmDelete {
                            label: format!(
                                "Linha {} de {} ({})?",
                                line_kind_label(&l.kind),
                                l.date,
                                fmt_int(l.quantity)
                            ),
                            action: DeleteAction::Line { id: l.id },
                        };
                    }
                }
                KeyCode::Char('e') | KeyCode::Enter if app.tab == 1 => {
                    if let Some(tx) = app.view.get(app.sel).cloned() {
                        next = Mode::TxForm(Box::new(app.form_from_tx(&tx)));
                    }
                }
                KeyCode::Char('d') if app.tab == 1 => {
                    if let Some(tx) = app.view.get(app.sel).cloned() {
                        let label = if tx.pair_id.is_some() {
                            format!("Transferência '{}' (as duas pernas)?", trunc(&tx.description, 28))
                        } else {
                            format!(
                                "'{}' {} ({})?",
                                trunc(&tx.description, 28),
                                db::fmt_amount(&tx.kind, tx.amount),
                                tx.account
                            )
                        };
                        next = Mode::ConfirmDelete {
                            label,
                            action: DeleteAction::Tx {
                                id: tx.id,
                                pair_id: tx.pair_id,
                            },
                        };
                    }
                }
                KeyCode::Char('/') if app.tab == 1 => {
                    next = Mode::Search;
                }
                KeyCode::Char('f') if app.tab == 1 => {
                    // cicla filtro de conta: todas -> cada conta
                    let mut ids: Vec<i64> = app.accounts_lite.iter().map(|a| a.id).collect();
                    let cur = app.f_account;
                    let pos = match cur {
                        None => None,
                        Some(id) => ids.iter().position(|x| *x == id),
                    };
                    let nxt = match pos {
                        None => ids.first().copied(),
                        Some(i) if i + 1 < ids.len() => Some(ids[i + 1]),
                        Some(_) => None,
                    };
                    if nxt.is_none() {
                        ids.clear();
                    }
                    app.f_account = nxt;
                    app.apply_filters();
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('c') if app.tab == 1 => {
                    let cats = app.categories.clone();
                    let pos = app
                        .f_category
                        .as_ref()
                        .and_then(|c| cats.iter().position(|x| x == c));
                    let nxt = match pos {
                        None => cats.first().cloned(),
                        Some(i) if i + 1 < cats.len() => Some(cats[i + 1].clone()),
                        Some(_) => None,
                    };
                    app.f_category = nxt;
                    app.apply_filters();
                    app.sel = 0;
                    app.offset = 0;
                }
                KeyCode::Char('x') if app.tab == 1 => {
                    app.f_account = None;
                    app.f_category = None;
                    app.f_search.clear();
                    app.apply_filters();
                    app.message = Some("filtros limpos".into());
                }
                _ => {}
            }
            app.mode = next;
            Ok(quit)
        }
        Mode::Search => {
            match k.code {
                KeyCode::Esc => {
                    app.f_search.clear();
                    app.apply_filters();
                }
                KeyCode::Enter => {}
                KeyCode::Backspace => {
                    app.f_search.pop();
                    app.sel = 0;
                    app.offset = 0;
                    app.apply_filters();
                }
                KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.f_search.clear();
                    app.sel = 0;
                    app.offset = 0;
                    app.apply_filters();
                }
                KeyCode::Char(c) => {
                    app.f_search.push(c);
                    app.sel = 0;
                    app.offset = 0;
                    app.apply_filters();
                }
                _ => {}
            }
            app.mode = Mode::Search;
            if k.code == KeyCode::Enter || k.code == KeyCode::Esc {
                app.mode = Mode::Normal;
            }
            Ok(false)
        }
        Mode::BackupForm(mut f) => {
            let mut keep = true;
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 3;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 2) % 3;
                    f.error = None;
                }
                KeyCode::Enter => match save_backup_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Char('u') if ctrl => match f.focus {
                    0 => f.file.clear(),
                    1 => f.password.clear(),
                    _ => f.confirm.clear(),
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.file.pop();
                    }
                    1 => {
                        f.password.pop();
                    }
                    _ => {
                        f.confirm.pop();
                    }
                },
                KeyCode::Char(c) if !c.is_control() && !ctrl => match f.focus {
                    0 => f.file.push(c),
                    1 => f.password.push(c),
                    _ => f.confirm.push(c),
                },
                _ => {}
            }
            if keep {
                app.mode = Mode::BackupForm(f);
            }
            Ok(false)
        }
        Mode::RestoreForm(mut f) => {
            let mut keep = true;
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down | KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 1) % 2;
                    f.error = None;
                }
                KeyCode::Enter => {
                    let file = f.file.trim().to_string();
                    let pw = f.password.clone();
                    if file.is_empty() {
                        f.error = Some("informe o arquivo do backup (.satofre)".into());
                    } else if !std::path::Path::new(&file).exists() {
                        f.error = Some(format!("arquivo não encontrado: {file}"));
                    } else if pw.is_empty() {
                        f.error = Some("informe a senha do backup".into());
                    } else {
                        match crate::backup::has_data(app.conn) {
                            Ok(true) => {
                                app.mode = Mode::ConfirmRestore {
                                    file,
                                    password: pw,
                                };
                                return Ok(false);
                            }
                            _ => match crate::backup::restore(app.conn, &file, &pw) {
                                Ok(_summary) => {
                                    let was_home = app.home;
                                    app.reload()?;
                                    if was_home {
                                        app.open_tab(0);
                                    }
                                    app.message = Some(format!("backup importado: {file}"));
                                    keep = false;
                                }
                                Err(e) => f.error = Some(e.to_string()),
                            },
                        }
                    }
                }
                KeyCode::Char('u') if ctrl => match f.focus {
                    0 => f.file.clear(),
                    _ => f.password.clear(),
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.file.pop();
                    }
                    _ => {
                        f.password.pop();
                    }
                },
                KeyCode::Char(c) if !c.is_control() && !ctrl => match f.focus {
                    0 => f.file.push(c),
                    _ => f.password.push(c),
                },
                _ => {}
            }
            if keep {
                app.mode = Mode::RestoreForm(f);
            }
            Ok(false)
        }
        Mode::ConfirmRestore { file, password } => {
            match k.code {
                KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Enter => {
                    match crate::backup::restore(app.conn, &file, &password) {
                        Ok(_summary) => {
                            let was_home = app.home;
                            app.reload()?;
                            if was_home {
                                app.open_tab(0);
                            }
                            app.message = Some(format!("backup importado: {file}"));
                        }
                        Err(e) => {
                            app.message = Some(format!("erro ao importar backup: {e}"));
                        }
                    }
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    app.message = Some("importação cancelada".into());
                }
                _ => {
                    app.mode = Mode::ConfirmRestore { file, password };
                    return Ok(false);
                }
            }
            Ok(false)
        }
        Mode::TxForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    let n = f.active().len();
                    f.focus = (f.focus + 1) % n;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    let n = f.active().len();
                    f.focus = (f.focus + n - 1) % n;
                    f.error = None;
                }
                KeyCode::Enter => match save_tx_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    match f.focused() {
                        Field::Kind => {
                            f.kind = f.kind.shift(d);
                            f.focus = f.focus.min(f.active().len() - 1);
                        }
                        Field::Account => {
                            let n = app.accounts_lite.len();
                            if n > 0 {
                                f.acc_idx = ((f.acc_idx as i32 + d).rem_euclid(n as i32)) as usize;
                            }
                        }
                        Field::ToAccount => {
                            let n = app.accounts_lite.len();
                            if n > 0 {
                                f.to_acc_idx = ((f.to_acc_idx as i32 + d).rem_euclid(n as i32)) as usize;
                            }
                        }
                        Field::Excluded => f.excluded = !f.excluded,
                        _ => {}
                    }
                }
                KeyCode::Char(' ') => match f.focused() {
                    Field::Excluded => f.excluded = !f.excluded,
                    Field::Kind => f.kind = f.kind.shift(1),
                    Field::Date => f.date.push(' '),
                    Field::Description => f.description.push(' '),
                    Field::Amount => f.amount.push(' '),
                    Field::ToAmount => f.to_amount.push(' '),
                    Field::Category => f.category.push(' '),
                    _ => {}
                },
                KeyCode::Backspace => match f.focused() {
                    Field::Date => {
                        f.date.pop();
                    }
                    Field::Description => {
                        f.description.pop();
                    }
                    Field::Amount => {
                        f.amount.pop();
                    }
                    Field::ToAmount => {
                        f.to_amount.pop();
                    }
                    Field::Category => {
                        f.category.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focused() {
                                Field::Date => f.date.clear(),
                                Field::Description => f.description.clear(),
                                Field::Amount => f.amount.clear(),
                                Field::ToAmount => f.to_amount.clear(),
                                Field::Category => f.category.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focused() {
                            Field::Date => f.date.push(c),
                            Field::Description => f.description.push(c),
                            Field::Amount => f.amount.push(c),
                            Field::ToAmount => f.to_amount.push(c),
                            Field::Category => f.category.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::TxForm(f);
            }
            Ok(false)
        }
        Mode::AccForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => f.focus = (f.focus + 1) % 3,
                KeyCode::BackTab | KeyCode::Up => f.focus = (f.focus + 2) % 3,
                KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if f.focus == 1 => {
                    f.kind_btc = !f.kind_btc;
                }
                KeyCode::Enter => match save_acc_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.name.pop();
                    }
                    2 => {
                        f.currency.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.name.clear(),
                                2 => f.currency.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            2 if !f.kind_btc => f.currency.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::AccForm(f);
            }
            Ok(false)
        }
        Mode::AssetForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 7;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 6) % 7;
                    f.error = None;
                }
                KeyCode::Enter => match save_asset_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right if f.focus == 1 => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    let n = ASSET_KINDS.len() as i32;
                    f.kind_idx = ((f.kind_idx as i32 + d).rem_euclid(n)) as usize;
                }
                KeyCode::Left | KeyCode::Right if f.focus == 6 => {
                    f.div_account = cycle_div_account(app, f.div_account, k.code == KeyCode::Right);
                }
                KeyCode::Char(' ') => match f.focus {
                    0 => f.name.push(' '),
                    1 => f.kind_idx = (f.kind_idx + 1) % ASSET_KINDS.len(),
                    6 => f.div_account = cycle_div_account(app, f.div_account, true),
                    _ => {}
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.name.pop();
                    }
                    2 => {
                        f.quantity.pop();
                    }
                    3 => {
                        f.price.pop();
                    }
                    4 => {
                        f.currency.pop();
                    }
                    5 => {
                        f.dividend.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.name.clear(),
                                2 => f.quantity.clear(),
                                3 => f.price.clear(),
                                4 => f.currency.clear(),
                                5 => f.dividend.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            2 => f.quantity.push(c),
                            3 => f.price.push(c),
                            4 => f.currency.push(c),
                            5 => f.dividend.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::AssetForm(f);
            }
            Ok(false)
        }
        Mode::ProfileForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Enter => match save_profile_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Backspace => {
                    f.name.pop();
                }
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            f.name.clear();
                        }
                    } else if !c.is_control() {
                        f.name.push(c);
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::ProfileForm(f);
            }
            Ok(false)
        }
        Mode::LineForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 5;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 4) % 5;
                    f.error = None;
                }
                KeyCode::Enter => match save_line_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right if f.focus == 1 => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    f.kind_idx = ((f.kind_idx as i32 + d).rem_euclid(3)) as usize;
                }
                KeyCode::Char(' ') => match f.focus {
                    0 => f.date.push(' '),
                    1 => f.kind_idx = (f.kind_idx + 1) % 3,
                    4 => f.comment.push(' '),
                    _ => {}
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.date.pop();
                    }
                    2 => {
                        f.quantity.pop();
                    }
                    3 => {
                        f.amount.pop();
                    }
                    4 => {
                        f.comment.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.date.clear(),
                                2 => f.quantity.clear(),
                                3 => f.amount.clear(),
                                4 => f.comment.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.date.push(c),
                            2 => f.quantity.push(c),
                            3 => f.amount.push(c),
                            4 => f.comment.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::LineForm(f);
            }
            Ok(false)
        }
        Mode::ConfirmDelete { label, action } => {
            match k.code {
                KeyCode::Char('s') | KeyCode::Char('y') | KeyCode::Char('S') | KeyCode::Char('Y') => {
                    match action {
                        DeleteAction::Tx { id, pair_id } => {
                            if let Some(pid) = pair_id {
                                db::delete_pair(app.conn, pid)?;
                            } else {
                                db::delete_tx(app.conn, id)?;
                            }
                            app.message = Some("transação excluída".into());
                        }
                        DeleteAction::Fixed { id } => {
                            db::delete_fixed(app.conn, id)?;
                            app.message = Some("despesa fixa excluída".into());
                        }
                        DeleteAction::Unlink { tx_id } => {
                            db::delete_tx(app.conn, tx_id)?;
                            app.message = Some("pagamento desfeito — ocorrência voltou a pendente".into());
                        }
                        DeleteAction::Asset { id } => {
                            db::delete_asset(app.conn, id)?;
                            app.message = Some("ativo excluído".into());
                        }
                        DeleteAction::Profile { id } => {
                            db::delete_profile(app.conn, id)?;
                            app.message = Some("perfil excluído".into());
                        }
                        DeleteAction::Line { id } => {
                            db::delete_line(app.conn, id)?;
                            app.message = Some("linha excluída".into());
                        }
                    }
                    app.reload()?;
                    if app.sel >= app.len() {
                        app.sel = app.len().saturating_sub(1);
                    }
                }
                _ => {
                    app.mode = Mode::ConfirmDelete { label, action };
                    return Ok(false);
                }
            }
            Ok(false)
        }
        Mode::FixedForm(mut f) => {
            let mut keep = true;
            match k.code {
                KeyCode::Esc => keep = false,
                KeyCode::Tab | KeyCode::Down => {
                    f.focus = (f.focus + 1) % 6;
                    f.error = None;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    f.focus = (f.focus + 5) % 6;
                    f.error = None;
                }
                KeyCode::Enter => match save_fixed_form(app, &mut f) {
                    Ok(msg) => {
                        app.message = Some(msg);
                        keep = false;
                    }
                    Err(e) => f.error = Some(e.to_string()),
                },
                KeyCode::Left | KeyCode::Right => {
                    let d = if k.code == KeyCode::Right { 1 } else { -1 };
                    match f.focus {
                        3 => {
                            let n = app.accounts_lite.len();
                            if n > 0 {
                                f.acc_idx = ((f.acc_idx as i32 + d).rem_euclid(n as i32)) as usize;
                            }
                        }
                        5 => f.enabled = !f.enabled,
                        _ => {}
                    }
                }
                KeyCode::Char(' ') => match f.focus {
                    0 => f.name.push(' '),
                    4 => f.category.push(' '),
                    5 => f.enabled = !f.enabled,
                    _ => {}
                },
                KeyCode::Backspace => match f.focus {
                    0 => {
                        f.name.pop();
                    }
                    1 => {
                        f.amount.pop();
                    }
                    2 => {
                        f.day.pop();
                    }
                    4 => {
                        f.category.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        if c == 'u' {
                            match f.focus {
                                0 => f.name.clear(),
                                1 => f.amount.clear(),
                                2 => f.day.clear(),
                                4 => f.category.clear(),
                                _ => {}
                            }
                        }
                    } else if !c.is_control() {
                        match f.focus {
                            0 => f.name.push(c),
                            1 => f.amount.push(c),
                            2 => f.day.push(c),
                            4 => f.category.push(c),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if keep {
                app.mode = Mode::FixedForm(f);
            }
            Ok(false)
        }
    }
}


/// Opções de "Creditar em": nenhuma conta, depois cada conta (bitcoin primeiro).
fn cycle_div_account(app: &App, cur: Option<i64>, forward: bool) -> Option<i64> {
    let mut opts: Vec<Option<i64>> = vec![None];
    opts.extend(app.accounts_lite.iter().map(|a| Some(a.id)));
    let i = opts.iter().position(|o| *o == cur).unwrap_or(0) as i32;
    let n = opts.len() as i32;
    opts[(i + if forward { 1 } else { -1 }).rem_euclid(n) as usize]
}
