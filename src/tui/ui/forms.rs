use crate::tui::*;
use crate::tui::theme::*;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Clear, Paragraph, Wrap,
};
use ratatui::Frame;

pub(super) fn draw_tx_form(f: &mut Frame, app: &App, fm: &TxForm) {
    let active = fm.active();
    let height = active.len() as u16 + 6;
    let area = centered_rect(f.area(), 68, height);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar transação"
    } else {
        "Nova transação"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let focused = fm.focused();
    let mut lines: Vec<Line> = Vec::new();
    for field in active {
        let is_f = field == focused;
        let label = label_span(field.label(), is_f);
        let value_span = match field {
            Field::Date => input_span(&fm.date, is_f, true),
            Field::Description => input_span(&fm.description, is_f, true),
            Field::Amount => input_span(&fm.amount, is_f, true),
            Field::ToAmount => input_span(&fm.to_amount, is_f, true),
            Field::Category => input_span(&fm.category, is_f, true),
            Field::Kind => input_span(&format!("‹ {} ›", fm.kind.label()), is_f, false),
            Field::Account => {
                let name = app
                    .accounts_lite
                    .get(fm.acc_idx)
                    .map(|a| format!("{} [{}]", a.name, a.currency))
                    .unwrap_or_else(|| "(sem contas)".into());
                input_span(&format!("‹ {name} ›"), is_f, false)
            }
            Field::ToAccount => {
                let name = app
                    .accounts_lite
                    .get(fm.to_acc_idx)
                    .map(|a| format!("{} [{}]", a.name, a.currency))
                    .unwrap_or_else(|| "(sem contas)".into());
                input_span(&format!("‹ {name} ›"), is_f, false)
            }
            Field::Excluded => input_span(
                if fm.excluded { "[x] Sim" } else { "[ ] Não" },
                is_f,
                false,
            ),
        };
        lines.push(Line::from(vec![label, value_span]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "Tab/↑↓ campo · ←→ opção · Ctrl+U limpar · Enter salvar · Esc cancelar",
        Style::default().fg(DIM),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_acc_form(f: &mut Frame, fm: &AccForm) {
    let area = centered_rect(f.area(), 58, 9);
    f.render_widget(Clear, area);
    let block = panel_block("Nova conta");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![
        Line::from(vec![
            label_span("Nome", fm.focus == 0),
            input_span(&fm.name, fm.focus == 0, true),
        ]),
        Line::from(vec![
            label_span("Tipo", fm.focus == 1),
            input_span(
                &format!("‹ {} ›", if fm.kind_btc { "Bitcoin (btc)" } else { "Fiat" }),
                fm.focus == 1,
                false,
            ),
        ]),
        Line::from(vec![
            label_span("Moeda", fm.focus == 2),
            if fm.kind_btc {
                input_span("(BTC)", false, false)
            } else {
                input_span(&fm.currency, fm.focus == 2, true)
            },
        ]),
    ];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_fixed_form(f: &mut Frame, app: &App, fm: &FixedForm) {
    let area = centered_rect(f.area(), 64, 12);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar despesa fixa"
    } else {
        "Nova despesa fixa"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let labels = ["Nome", "Valor", "Dia", "Conta", "Categoria", "Ativa"];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.name, is_f, true),
            1 => input_span(&fm.amount, is_f, true),
            2 => input_span(&fm.day, is_f, true),
            3 => {
                let name = app
                    .accounts_lite
                    .get(fm.acc_idx)
                    .map(|a| format!("{} [{}]", a.name, a.currency))
                    .unwrap_or_else(|| "(sem contas)".into());
                input_span(&format!("‹ {name} ›"), is_f, false)
            }
            4 => input_span(&fm.category, is_f, true),
            _ => input_span(if fm.enabled { "[x] Sim" } else { "[ ] Não" }, is_f, false),
        };
        lines.push(Line::from(vec![label_span(lab, is_f), value]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_asset_form(f: &mut Frame, app: &App, fm: &AssetForm) {
    let area = centered_rect(f.area(), 64, 14);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar ativo"
    } else {
        "Novo ativo"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let labels = [
        "Nome",
        "Tipo",
        "Quantidade",
        "Preço",
        "Moeda",
        "Div./ação/dia",
        "Creditar em",
    ];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.name, is_f, true),
            1 => input_span(
                &format!("‹ {} ›", ASSET_KINDS[fm.kind_idx.min(ASSET_KINDS.len() - 1)]),
                is_f,
                false,
            ),
            2 => input_span(&fm.quantity, is_f, true),
            3 => input_span(&fm.price, is_f, true),
            4 => input_span(&fm.currency, is_f, true),
            5 => input_span(
                if fm.dividend.is_empty() { "0" } else { &fm.dividend },
                is_f,
                true,
            ),
            _ => {
                let acc = fm
                    .div_account
                    .and_then(|id| app.accounts_lite.iter().find(|a| a.id == id))
                    .map(|a| a.name.as_str())
                    .unwrap_or("não creditar");
                input_span(&format!("‹ {acc} ›"), is_f, false)
            }
        };
        lines.push(Line::from(vec![label_span(lab, is_f), value]));
    }
    lines.push(Line::from(Span::styled(
        if fm.div_account.is_some() {
            "lança o dividendo estimado todo dia nessa conta"
        } else {
            "← → escolhe a conta que recebe o dividendo todo dia"
        },
        Style::default().fg(DIM),
    )));
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_profile_form(f: &mut Frame, fm: &ProfileForm) {
    let area = centered_rect(f.area(), 52, 7);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Renomear perfil"
    } else {
        "Novo perfil de preço médio"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut lines = vec![Line::from(vec![
        label_span("Nome", true),
        input_span(&fm.name, true, true),
    ])];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_line_form(f: &mut Frame, fm: &LineForm) {
    let area = centered_rect(f.area(), 66, 11);
    f.render_widget(Clear, area);
    let title = if fm.editing_id.is_some() {
        "Editar linha do perfil"
    } else {
        "Nova linha do perfil"
    };
    let block = panel_block(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let labels = ["Data", "Tipo", "Sats", "Valor (R$)", "Comentário"];
    let mut lines: Vec<Line> = Vec::new();
    for (i, lab) in labels.iter().enumerate() {
        let is_f = fm.focus == i;
        let value = match i {
            0 => input_span(&fm.date, is_f, true),
            1 => input_span(
                &format!("‹ {} ›", line_kind_label(LINE_KIND_IDS[fm.kind_idx.min(2)])),
                is_f,
                false,
            ),
            2 => input_span(&fm.quantity, is_f, true),
            3 => input_span(&fm.amount, is_f, true),
            _ => input_span(&fm.comment, is_f, true),
        };
        lines.push(Line::from(vec![label_span(lab, is_f), value]));
    }
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn wide_input_span(shown_text: &str, focused: bool, width: usize) -> Span<'static> {
    let style = if focused {
        Style::default().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(TEXT).bg(Color::Rgb(33, 38, 45))
    };
    Span::styled(format!(" {shown_text:<width$} "), style)
}

fn file_span(value: &str, focused: bool, width: usize) -> Span<'static> {
    let mut shown = trunc(value, width.saturating_sub(1));
    if focused {
        shown.push('▏');
    }
    wide_input_span(&shown, focused, width)
}

fn masked_span(value: &str, focused: bool, width: usize) -> Span<'static> {
    let mut shown = "•".repeat(value.chars().count());
    if focused {
        shown.push('▏');
    }
    wide_input_span(&shown, focused, width)
}

pub(super) fn draw_backup_form(f: &mut Frame, _app: &App, fm: &BackupForm) {
    let area = centered_rect(f.area(), 82, 14);
    f.render_widget(Clear, area);
    let block = panel_block("Exportar backup para pendrive");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = 48usize;
    let mut lines = vec![
        Line::from(vec![
            label_span("Arquivo", fm.focus == 0),
            file_span(&fm.file, fm.focus == 0, w),
        ]),
        Line::from(vec![
            label_span("Senha", fm.focus == 1),
            masked_span(&fm.password, fm.focus == 1, w),
        ]),
        Line::from(vec![
            label_span("Confirmar", fm.focus == 2),
            masked_span(&fm.confirm, fm.focus == 2, w),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Arquivo criptografado (.satofre) com todos os dados — copie para o pendrive.",
            Style::default().fg(MUTED),
        )),
        Line::from(Span::styled(
            "No outro PC: abra o satofre, tecle i (ou Início › Importar backup) e informe o arquivo e a senha.",
            Style::default().fg(DIM),
        )),
        Line::from(""),
    ];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "Tab/↑↓ campo · Ctrl+U limpar · Enter exportar · Esc cancelar",
        Style::default().fg(DIM),
    )));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

pub(super) fn draw_restore_form(f: &mut Frame, fm: &RestoreForm) {
    let area = centered_rect(f.area(), 82, 13);
    f.render_widget(Clear, area);
    let block = panel_block("Importar backup de outro PC / pendrive");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = 48usize;
    let mut lines = vec![
        Line::from(vec![
            label_span("Arquivo", fm.focus == 0),
            file_span(&fm.file, fm.focus == 0, w),
        ]),
        Line::from(vec![
            label_span("Senha", fm.focus == 1),
            masked_span(&fm.password, fm.focus == 1, w),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Selecione o arquivo .satofre e digite a senha usada ao exportar.",
            Style::default().fg(MUTED),
        )),
        Line::from(Span::styled(
            "O backup substitui TODOS os dados atuais deste banco (será pedida confirmação se já houver dados).",
            Style::default().fg(DIM),
        )),
        Line::from(""),
    ];
    if let Some(err) = &fm.error {
        lines.push(Line::from(Span::styled(
            format!("! {err}"),
            Style::default().fg(RED),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "Tab/↑↓ campo · Ctrl+U limpar · Enter importar · Esc cancelar",
        Style::default().fg(DIM),
    )));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

pub(super) fn draw_confirm_restore(f: &mut Frame, file: &str) {
    let area = centered_rect(f.area(), 68, 9);
    f.render_widget(Clear, area);
    let block = panel_block("Confirmar importação de backup");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let txt = vec![
        Line::from(Span::styled(
            "Isto substitui TODOS os dados atuais pelo backup:",
            Style::default().fg(TEXT),
        )),
        Line::from(Span::styled(
            trunc(file, 60),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                " s ",
                Style::default().bg(ACCENT).fg(BG).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" importar      ", Style::default().fg(MUTED)),
            Span::styled(" n / Esc ", Style::default().bg(SELBG).fg(TEXT)),
            Span::styled(" cancelar", Style::default().fg(MUTED)),
        ]),
    ];
    f.render_widget(Paragraph::new(txt).wrap(Wrap { trim: true }), inner);
}
