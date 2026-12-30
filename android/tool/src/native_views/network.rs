//! Offline builds and plain HTTP from `app.ts` (LLP 1133.036 D5). Android refuses it to every host that the network
//! security configuration does not name, and a configuration cannot name a range of addresses. So
//! the host sends these requests under one name that no server can have, through its own relay,
//! to the address that the worker checked. HLS starts use a one-use master on IPv4 loopback.

use super::{write, Result};
use std::collections::HashMap;
use std::path::Path;

/// The name in `AppHttp.kt`. `.invalid` never resolves (RFC 6761 §6.4).
const NAME: &str = "plain-http.exact.invalid";
const LOOPBACK: &str = "127.0.0.1";
const RESOURCE: &str = "@xml/exact_network";
pub(super) const FILE: &str = "res/xml/exact_network.xml";

#[cfg(test)]
pub(super) fn check_offline(plan: &exact_plan::Plan, module: Option<&[u8]>) -> Result<()> {
    check_offline_with_app_code(plan, module, false, false)
}

pub(super) fn check_offline_with_app_code(
    plan: &exact_plan::Plan,
    module: Option<&[u8]>,
    has_app_code: bool,
    app_code_sends: bool,
) -> Result<()> {
    let refuse = |feature: &str| Err(format!("Remove {feature} or omit --offline."));
    if !plan.fetches.is_empty() {
        return refuse("remote data fetches");
    }
    if app_code_sends {
        return refuse("app.rs network requests");
    }
    if module.is_none() && !has_app_code && exact_core_plan::has_app_sources(plan) {
        return Err("Supply app.ibc to check network grants or omit --offline.".into());
    }
    if let Some(bytes) = module {
        if !exact_js_ibex::fetch_grants(bytes)
            .map_err(|e| e.to_string())?
            .is_empty()
        {
            return refuse("app.ts network requests");
        }
    }
    if super::push::used(plan) {
        return refuse("push notifications");
    }
    if super::maps::used(plan) {
        return refuse("network maps");
    }
    if plan.account_call().is_some() {
        return refuse("account calls");
    }
    if exact_core_plan::any_command(plan, |name, _| name == "navigate") {
        return refuse("iframe navigate calls");
    }
    if contract::needs_network_source(plan) {
        return Err("Use a bundled image, media file or frame with a known local source, or omit --offline.".into());
    }
    Ok(())
}

// Check contributions before assembly folds a module's request into the host's declaration.
pub(super) fn omit_permissions(
    base: &mut String,
    contributions: &[super::BundleContribution],
) -> Result<()> {
    const NETWORK: [&str; 2] = [
        "android.permission.INTERNET",
        "android.permission.ACCESS_NETWORK_STATE",
    ];
    for item in contributions {
        if let super::BundleContribution::AndroidPermission { name } = item {
            if NETWORK.contains(&name.as_str()) {
                return Err(format!(
                    "Remove the module request for {name} or omit --offline."
                ));
            }
        }
    }
    let xml = roxmltree::Document::parse(base).map_err(|e| e.to_string())?;
    let android = "http://schemas.android.com/apk/res/android";
    let declarations: Vec<_> = xml
        .root_element()
        .children()
        .filter(|node| node.has_tag_name("uses-permission"))
        .filter(|node| {
            node.attribute((android, "name"))
                .is_some_and(|name| NETWORK.contains(&name))
        })
        .map(|node| node.range())
        .collect();
    for range in declarations.into_iter().rev() {
        base.replace_range(range, "");
    }
    Ok(())
}

/// Put the configuration beside the app's other small resources and name it in `manifest`.
pub(super) fn stage(resources: &Path, manifest: &str, plain: bool, video: bool) -> Result<String> {
    let folder = resources.join("xml");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut domains = String::new();
    if plain {
        domains.push_str(&format!(
            r#"<domain includeSubdomains="true">{NAME}</domain>"#
        ));
    }
    if video {
        domains.push_str(&format!("<domain>{LOOPBACK}</domain>"));
    }
    write(&folder, "exact_network.xml", format!(
        "<network-security-config><domain-config cleartextTrafficPermitted=\"true\">{domains}</domain-config></network-security-config>"
    ))?;
    let application = format!("<application android:networkSecurityConfig=\"{RESOURCE}\"");
    Ok(manifest.replacen("<application", &application, 1))
}

/// Whether the app's bytecode may send plain HTTP.
pub(super) fn sends(module: Option<&[u8]>) -> Result<bool> {
    let sends = module.map(exact_js_ibex::grants_plain_http).transpose();
    Ok(sends.map_err(|e| e.to_string())? == Some(true))
}

#[cfg(test)]
pub(crate) fn verify(
    tree: &str,
    entries: &HashMap<&str, &[u8]>,
    module: Option<&[u8]>,
    allow_cleartext: bool,
    read: impl FnOnce(&str) -> Result<String>,
) -> Result<()> {
    verify_with_app_code(tree, entries, module, false, false, allow_cleartext, read)
}

/// The configuration opens only the names needed by app code and video. An APK that permits all plain HTTP for local development has none,
/// because Android would obey only the configuration. `read` returns the text of a compiled XML
/// file.
pub(crate) fn verify_with_app_code(
    tree: &str,
    entries: &HashMap<&str, &[u8]>,
    module: Option<&[u8]>,
    app_code_plain_http: bool,
    video: bool,
    allow_cleartext: bool,
    read: impl FnOnce(&str) -> Result<String>,
) -> Result<()> {
    let plain = sends(module)? || app_code_plain_http;
    let needed = !allow_cleartext && (plain || video);
    let key = "networkSecurityConfig(0x01010527)";
    let named = crate::verify::attribute(tree, "      E: application ", key);
    let named = named.is_some_and(|values| !values.is_empty());
    if (named, entries.contains_key(FILE)) != (needed, needed) {
        return Err(if needed {
            format!("the app needs plain HTTP and the APK lacks {FILE}. Rebuild the APK.")
        } else {
            "the APK has a network security configuration that its app code does not need. Rebuild the APK.".into()
        });
    }
    if needed {
        let text = read(FILE)?;
        let parts = text.lines().map(str::trim_start).filter_map(|line| {
            let tag = line
                .strip_prefix("E: ")
                .and_then(|tag| tag.split(' ').next());
            tag.or_else(|| line.strip_prefix("T: '")?.strip_suffix('\''))
        });
        let mut ours = vec!["network-security-config", "domain-config"];
        if plain {
            ours.extend(["domain", NAME]);
        }
        if video {
            ours.extend(["domain", LOOPBACK]);
        }
        if !parts.eq(ours) {
            return Err(format!(
                "{FILE} in the APK is not the one that Exact writes:\n{text}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
