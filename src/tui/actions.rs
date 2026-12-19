use anyhow::Result;
use satofre::service;
use super::*;

fn acc_id(app: &App, idx: usize) -> Result<i64> {
    if app.accounts_lite.is_empty() {
        anyhow::bail!("nenhuma conta cadastrada");
    }
    Ok(app.accounts_lite[idx.min(app.accounts_lite.len() - 1)].id)
}

pub(super) fn save_tx_form(app: &mut App, f: &mut TxForm) -> Result<String> {
    let input = service::TxInput {
        editing_id: f.editing_id,
        fixed_link: f.fixed_link.clone(),
        kind: f.kind,
        date: f.date.clone(),
        description: f.description.clone(),
        amount: f.amount.clone(),
        account_id: acc_id(app, f.acc_idx)?,
        to_account_id: acc_id(app, f.to_acc_idx)?,
        to_amount: f.to_amount.clone(),
        category: f.category.clone(),
        excluded: f.excluded,
    };
    let msg = service::save_tx(app.conn, &input)?;
    app.reload()?;
    Ok(msg)
}

pub(super) fn save_acc_form(app: &mut App, f: &mut AccForm) -> Result<String> {
    let msg = service::create_account(app.conn, &f.name, f.kind_btc, &f.currency)?;
    app.reload()?;
    Ok(msg)
}

pub(super) fn shift_month(m: &str, delta: i32) -> String {
    service::shift_month(m, delta)
}

pub(super) fn save_fixed_form(app: &mut App, f: &mut FixedForm) -> Result<String> {
    let input = service::FixedInput {
        editing_id: f.editing_id,
        name: f.name.clone(),
        amount: f.amount.clone(),
        day: f.day.clone(),
        account_id: acc_id(app, f.acc_idx)?,
        category: f.category.clone(),
        enabled: f.enabled,
    };
    let msg = service::save_fixed(app.conn, &input)?;
    app.reload()?;
    Ok(msg)
}

pub(super) fn save_asset_form(app: &mut App, f: &mut AssetForm) -> Result<String> {
    let input = service::AssetInput {
        editing_id: f.editing_id,
        name: f.name.clone(),
        kind: ASSET_KINDS[f.kind_idx.min(ASSET_KINDS.len() - 1)].to_string(),
        quantity: f.quantity.clone(),
        price: f.price.clone(),
        currency: f.currency.clone(),
        dividend: f.dividend.clone(),
        dividend_account: f.div_account,
    };
    let msg = service::save_asset(app.conn, &input)?;
    app.reload()?;
    Ok(msg)
}

pub(super) fn save_profile_form(app: &mut App, f: &mut ProfileForm) -> Result<String> {
    let msg = service::save_profile(app.conn, f.editing_id, &f.name)?;
    app.reload()?;
    Ok(msg)
}

pub(super) fn save_line_form(app: &mut App, f: &mut LineForm) -> Result<String> {
    let input = service::LineInput {
        editing_id: f.editing_id,
        profile_id: f.profile_id,
        kind: LINE_KIND_IDS[f.kind_idx.min(2)].to_string(),
        date: f.date.clone(),
        quantity: f.quantity.clone(),
        amount: f.amount.clone(),
        comment: f.comment.clone(),
    };
    let msg = service::save_line(app.conn, &input)?;
    app.reload()?;
    Ok(msg)
}

pub(super) fn default_backup_file(db_path: &str) -> String {
    service::default_backup_file(db_path)
}

pub(super) fn backup_form(db_path: &str) -> Mode {
    Mode::BackupForm(Box::new(BackupForm {
        file: default_backup_file(db_path),
        password: String::new(),
        confirm: String::new(),
        focus: 0,
        error: None,
    }))
}

pub(super) fn restore_form() -> Mode {
    Mode::RestoreForm(Box::new(RestoreForm {
        file: String::new(),
        password: String::new(),
        focus: 0,
        error: None,
    }))
}

pub(super) fn save_backup_form(app: &mut App, f: &mut BackupForm) -> Result<String> {
    let msg = service::make_backup(app.conn, &f.file, &f.password, &f.confirm)?;
    Ok(format!("{msg} — copie o arquivo para o pendrive"))
}
