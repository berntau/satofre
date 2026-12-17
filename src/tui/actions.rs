use anyhow::Result;
use chrono::NaiveDate;
use crate::db;
use super::*;

pub(super) fn save_tx_form(app: &mut App, f: &mut TxForm) -> Result<String> {
    let date = f.date.trim().to_string();
    if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
        anyhow::bail!("data inválida — use AAAA-MM-DD");
    }
    let description = f.description.trim().to_string();
    if description.is_empty() {
        anyhow::bail!("descrição vazia");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow::anyhow!("valor inválido (use número positivo, ex.: 25.00)"))?;
    if app.accounts_lite.is_empty() {
        anyhow::bail!("nenhuma conta cadastrada");
    }
    let acc = &app.accounts_lite[f.acc_idx.min(app.accounts_lite.len() - 1)].clone();
    let cat_name = f.category.trim();
    let cat_id = if cat_name.is_empty() {
        None
    } else {
        Some(db::get_or_create_category(app.conn, cat_name)?)
    };
    let excluded = f.excluded;

    // chamada de edição: apaga o que existia (e a outra perna, se transferência)
    if let Some(id) = f.editing_id {
        if let Some(pid) = db::transactions(app.conn)?
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.pair_id)
        {
            db::delete_pair(app.conn, pid)?;
        } else {
            db::delete_tx(app.conn, id)?;
        }
    }

    let msg;
    match f.kind {
        TxKind::Expense | TxKind::Income => {
            let units = to_units(amount, &acc.kind);
            let signed = if f.kind == TxKind::Expense { -units } else { units };
            db::insert_tx(
                app.conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: acc.id,
                    amount: signed,
                    excluded,
                    pair_id: None,
                    fixed_expense_id: f.fixed_link.as_ref().map(|(id, _)| *id),
                    fixed_ref: f.fixed_link.as_ref().map(|(_, r)| r.clone()),
                },
            )?;
            msg = format!("{} salva: {}", f.kind.label().to_lowercase(), description);
        }
        TxKind::Transfer => {
            let to = app.accounts_lite[f.to_acc_idx.min(app.accounts_lite.len() - 1)].clone();
            if to.id == acc.id {
                anyhow::bail!("conta destino igual à origem");
            }
            let to_amount =
                parse_amount(&f.to_amount).ok_or_else(|| anyhow::anyhow!("valor destino inválido"))?;
            let pid = db::next_pair_id(app.conn)?;
            db::insert_tx(
                app.conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: acc.id,
                    amount: -to_units(amount, &acc.kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            db::insert_tx(
                app.conn,
                &db::NewTx {
                    date: date.clone(),
                    description: description.clone(),
                    category_id: cat_id,
                    account_id: to.id,
                    amount: to_units(to_amount, &to.kind),
                    excluded,
                    pair_id: Some(pid),
                    fixed_expense_id: None,
                    fixed_ref: None,
                },
            )?;
            msg = format!("transferência salva: {} → {}", acc.name, to.name);
        }
    }
    app.reload()?;
    Ok(msg)
}

pub(super) fn save_acc_form(app: &mut App, f: &mut AccForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    if app.accounts_lite.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
        anyhow::bail!("já existe uma conta com esse nome");
    }
    let (kind, cur) = if f.kind_btc {
        ("btc", "BTC".to_string())
    } else {
        let c = f.currency.trim().to_uppercase();
        if c.len() != 3 || !c.chars().all(|ch| ch.is_ascii_alphabetic()) {
            anyhow::bail!("moeda inválida (use 3 letras, ex.: BRL)");
        }
        ("fiat", c)
    };
    db::get_or_create_account(app.conn, &name, kind, &cur)?;
    app.reload()?;
    Ok(format!("conta criada: {name} [{cur}]"))
}

pub(super) fn shift_month(m: &str, delta: i32) -> String {
    let base = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let nd = if delta >= 0 {
        base.checked_add_months(Months::new(delta as u32))
    } else {
        base.checked_sub_months(Months::new((-delta) as u32))
    }
    .unwrap_or(base);
    nd.format("%Y-%m").to_string()
}

pub(super) fn save_fixed_form(app: &mut App, f: &mut FixedForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow::anyhow!("valor inválido (ex.: 206.90)"))?;
    let day: i64 = f
        .day
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("dia inválido (1 a 28)"))?;
    if !(1..=28).contains(&day) {
        anyhow::bail!("dia deve ser entre 1 e 28");
    }
    if app.accounts_lite.is_empty() {
        anyhow::bail!("nenhuma conta cadastrada");
    }
    let acc = app.accounts_lite[f.acc_idx.min(app.accounts_lite.len() - 1)].clone();
    let cat_id = if f.category.trim().is_empty() {
        None
    } else {
        Some(db::get_or_create_category(app.conn, f.category.trim())?)
    };
    let nf = db::NewFixed {
        name: name.clone(),
        amount: to_units(amount, &acc.kind),
        day,
        account_id: acc.id,
        category_id: cat_id,
        enabled: f.enabled,
    };
    if let Some(id) = f.editing_id {
        db::update_fixed(app.conn, id, &nf)?;
    } else {
        db::insert_fixed(app.conn, &nf)?;
    }
    app.reload()?;
    Ok(format!("despesa fixa salva: {name}"))
}

pub(super) fn save_asset_form(app: &mut App, f: &mut AssetForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    let quantity: f64 = f
        .quantity
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| anyhow::anyhow!("quantidade inválida (ex.: 2.1909)"))?;
    if quantity < 0.0 || !quantity.is_finite() {
        anyhow::bail!("quantidade inválida");
    }
    let price: f64 = f
        .price
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| anyhow::anyhow!("preço inválido (ex.: 70.42)"))?;
    if price < 0.0 || !price.is_finite() {
        anyhow::bail!("preço inválido");
    }
    let currency = f.currency.trim().to_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        anyhow::bail!("moeda inválida (3 letras, ex.: USD)");
    }
    let dividend: f64 = if f.dividend.trim().is_empty() {
        0.0
    } else {
        f.dividend
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| anyhow::anyhow!("dividendo inválido (ex.: 0.0502)"))?
    };
    if dividend < 0.0 || !dividend.is_finite() {
        anyhow::bail!("dividendo inválido");
    }
    let kind = ASSET_KINDS[f.kind_idx.min(ASSET_KINDS.len() - 1)];
    if let Some(id) = f.editing_id {
        db::update_asset(app.conn, id, &name, kind, quantity, price, &currency, dividend)?;
    } else {
        db::insert_asset(app.conn, &name, kind, quantity, price, &currency, dividend)?;
    }
    app.reload()?;
    Ok(format!("ativo salvo: {name}"))
}

pub(super) fn save_profile_form(app: &mut App, f: &mut ProfileForm) -> Result<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() {
        anyhow::bail!("nome vazio");
    }
    if let Some(id) = f.editing_id {
        db::update_profile(app.conn, id, &name)?;
    } else {
        db::insert_profile(app.conn, &name)?;
    }
    app.reload()?;
    Ok(format!("perfil salvo: {name}"))
}

pub(super) fn save_line_form(app: &mut App, f: &mut LineForm) -> Result<String> {
    let date = f.date.trim().to_string();
    if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
        anyhow::bail!("data inválida — use AAAA-MM-DD");
    }
    let qty: i64 = f
        .quantity
        .trim()
        .replace('.', "")
        .parse()
        .map_err(|_| anyhow::anyhow!("quantidade inválida (em sats, só números)"))?;
    if qty <= 0 {
        anyhow::bail!("quantidade deve ser > 0");
    }
    let amount = parse_amount(&f.amount).ok_or_else(|| anyhow::anyhow!("valor inválido (ex.: 100.00)"))?;
    let cents = (amount * 100.0).round() as i64;
    let kind = LINE_KIND_IDS[f.kind_idx.min(2)];
    let comment = f.comment.trim().to_string();
    if let Some(id) = f.editing_id {
        db::update_line(app.conn, id, kind, &date, qty, cents, &comment)?;
    } else {
        db::insert_line(app.conn, f.profile_id, kind, &date, qty, cents, &comment)?;
    }
    app.reload()?;
    Ok("linha salva".into())
}

pub(super) fn default_backup_file(db_path: &str) -> String {
    let date = chrono::Local::now().format("%d-%m-%Y");
    let p = std::path::Path::new(db_path);
    let dir = p
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map(|d| d.to_path_buf())
        .unwrap_or_default();
    dir.join(format!("satofre-backup-{date}.satofre"))
        .to_string_lossy()
        .to_string()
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
    let file = f.file.trim().to_string();
    if file.is_empty() {
        anyhow::bail!("informe o arquivo de destino (ex.: E:\\satofre-backup.satofre)");
    }
    if f.password.is_empty() {
        anyhow::bail!("senha vazia não é permitida");
    }
    if f.password != f.confirm {
        anyhow::bail!("as senhas não conferem");
    }
    let path = std::path::Path::new(&file);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            anyhow::bail!("pasta não encontrada: {}", parent.display());
        }
    }
    let n = crate::backup::backup(app.conn, &file, &f.password)?;
    Ok(format!(
        "backup criado: {file} ({n} tabelas) — copie o arquivo para o pendrive"
    ))
}
