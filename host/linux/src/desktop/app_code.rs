//! Connect compiled app code (`app.rs`, `app.c`) to GTK presenters (LLP 1279).
use super::*;
use crate::app_code::AppCode;
#[cfg(feature = "desktop-script-app-code")]
use crate::{app_code::ScriptWithAppCode, worker::Requests};
use exact_plan::Plan;
#[cfg(feature = "desktop-script-app-code")]
use std::path::PathBuf;

fn library_path() -> Result<std::path::PathBuf, String> {
    Ok(std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(api::app_code::FILE))
}

fn verify_and_digest(app: &api::App) -> Result<([u8; 32], std::path::PathBuf), String> {
    let code = app
        .app_code
        .as_ref()
        .ok_or("Missing compiled app code metadata")?;
    let path = library_path()?;
    code.check(&path)?;
    Ok((code.digest_bytes()?, path))
}

pub fn run<const HTTP: bool>() -> Result<(), String> {
    let provider = match HTTP {
        true => api::Provider::AppCodeHttp,
        false => api::Provider::AppCode,
    };
    let Some((bundle, dev, entry)) = entry::package_for::<true>(provider)? else {
        return Ok(());
    };
    let (app, plan) = bundle.decode(|data| api::app_code::decode_window::<true>(data, provider))?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--verify")
    {
        verify_and_digest(&app)?;
        return entry::check_surfaces(&app);
    }
    if dev && !app.dev {
        return Err("Use a development build for --dev".into());
    }
    entry.admit(&plan)?;
    let Some(entry) = entry.first(&plan, dev)? else {
        return Ok(());
    };
    let (digest, path) = verify_and_digest(&app)?;
    let dev_nav = (dev && plan.router.is_some())
        .then(|| data_dir(&app).ok())
        .flatten();
    let open = move |plan: &Plan| {
        Ok(AppCode::open_file(&path, Some(digest), plan, HTTP)?.with_dev_nav(dev_nav.clone()))
    };
    windows::run::<true, _>(app, plan, entry, dev, open)
}

#[cfg(feature = "desktop-script-app-code")]
pub fn run_script<const HTTP: bool, S: Requests + Default>() -> Result<(), String> {
    let provider = match HTTP {
        true => api::Provider::ScriptAppCodeHttp,
        false => api::Provider::ScriptAppCode,
    };
    let Some((bundle, dev, entry)) = entry::package_for::<true>(provider)? else {
        return Ok(());
    };
    let (mut app, plan) =
        bundle.decode(|data| api::app_code::decode_script_window::<true>(data, provider, HTTP))?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--verify")
    {
        verify_and_digest(&app)?;
        return entry::check_surfaces(&app);
    }
    if dev && !app.dev {
        return Err("Use a development build for --dev".into());
    }
    entry.admit(&plan)?;
    let Some(entry) = entry.first(&plan, dev)? else {
        return Ok(());
    };
    let (digest, path) = verify_and_digest(&app)?;
    let code_http = app.app_code.as_ref().is_some_and(|c| c.http);
    let Some(api::Payload::Script(module)) = app.payload.take() else {
        return Err("Missing app.ts module".into());
    };
    let folder: Result<PathBuf, String> = data_dir(&app);
    let dev_nav = (dev && plan.router.is_some())
        .then(|| folder.as_ref().ok().cloned())
        .flatten();
    let open = move |plan: &Plan| {
        let app_code = AppCode::open_file(&path, Some(digest), plan, HTTP && code_http)?
            .with_dev_nav(dev_nav.clone());
        let files = S::default();
        files.keep(folder.clone());
        ScriptWithAppCode::open(app_code, plan.clone(), module.clone(), files)
    };
    windows::run::<true, _>(app, plan, entry, dev, open)
}
