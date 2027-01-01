use super::{hex, KotlinAarsReceipt, RECEIPT_ASSET};
use crate::native_views::resources::Receipt as ResourceReceipt;
use crate::{verify, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(crate) fn verify_cleartext_and_network(
    tree: &str,
    entries: &HashMap<&str, &[u8]>,
    ibc_bytes: Option<&[u8]>,
    app_code_plain_http: &exact_grants::PlainHttp,
    allow_cleartext: bool,
    app_dir: Option<&Path>,
    kotlin_aars: Option<&KotlinAarsReceipt>,
    read_xml: impl FnOnce(&str) -> Result<String>,
) -> Result<()> {
    let author_cleartext = kotlin_aars.is_some_and(|k| k.author_cleartext);
    if author_cleartext {
        if let Some(app) = app_dir {
            reject_if!(!app.join("AndroidManifest.xml").is_file() =>
                "{RECEIPT_ASSET} claims author cleartext without AndroidManifest.xml beside app.kt");
        }
    }
    crate::hybrid_verify::check_cleartext(tree, allow_cleartext || author_cleartext)?;
    if kotlin_aars.is_some_and(|k| k.custom_network_security_config) {
        let named = verify::attribute(
            tree,
            "      E: application ",
            "networkSecurityConfig(0x01010527)",
        );
        reject_if!(named.is_none_or(|v| v.is_empty()) =>
            "{RECEIPT_ASSET} declares custom networkSecurityConfig, but AndroidManifest.xml omits it");
        return Ok(());
    }
    crate::native_views::network::verify_with_app_code(
        tree,
        entries,
        ibc_bytes,
        app_code_plain_http,
        allow_cleartext,
        read_xml,
    )
}

pub(crate) fn parse_and_verify_resources(
    bytes: Option<&[u8]>,
    app_dir: Option<&Path>,
    dex_classes: &HashSet<String>,
    resources: ResourceReceipt,
    inventory: Option<&[u8]>,
    modules: Option<&[u8]>,
) -> Result<Option<KotlinAarsReceipt>> {
    let parsed = parse_receipt(bytes, app_dir, dex_classes)?;
    verify_resources(resources, inventory, modules, parsed.as_ref())?;
    Ok(parsed)
}

pub(crate) fn parse_receipt(
    bytes: Option<&[u8]>,
    app_dir: Option<&Path>,
    dex_classes: &HashSet<String>,
) -> Result<Option<KotlinAarsReceipt>> {
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    let has_kotlin_app = app_dir.is_some_and(|app| app.join("app.kt").is_file())
        || dex_classes.contains("ExactAppEntry")
        || dex_classes
            .iter()
            .any(|c| c.starts_with("exact.module.") && c.ends_with(".ExactAppEntry"));
    reject_if!(!has_kotlin_app =>
        "{RECEIPT_ASSET} present on APK without compiled app.kt (violates P9)");
    let parsed: KotlinAarsReceipt =
        serde_json::from_slice(bytes).map_err(|e| format!("{RECEIPT_ASSET}: {e}"))?;
    Ok(Some(parsed))
}

pub(crate) fn verify_resources(
    resources: ResourceReceipt,
    inventory: Option<&[u8]>,
    modules: Option<&[u8]>,
    kotlin_aars: Option<&KotlinAarsReceipt>,
) -> Result<()> {
    if let Some(expected_files) = kotlin_aars.and_then(|k| k.resources.as_ref()) {
        if &resources.files != expected_files {
            bail!("compiled Android resources disagree with {RECEIPT_ASSET}");
        }
        return Ok(());
    }
    resources.verify(inventory, modules)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn verify_components_and_services(
    dex_classes: &HashSet<String>,
    modules: Option<&[u8]>,
    resource_inventory: Option<&[u8]>,
    notice_digest: Option<[u8; 32]>,
    components: Option<[u8; 32]>,
    services: &crate::native_views::Services,
    keep: Option<&[u8]>,
    kotlin_aars: Option<&KotlinAarsReceipt>,
) -> Result<()> {
    let Some(kaars) = kotlin_aars else {
        return crate::native_views::check_release_class(
            dex_classes,
            modules,
            resource_inventory,
            notice_digest,
            components,
            services,
            keep,
        );
    };

    // Every META-INF/services entry (both provider and service) must exist in DEX.
    for (svc, impls) in services {
        if !dex_classes.contains(svc) {
            bail!("Missing service class {svc} in Android DEX.");
        }
        for imp in impls {
            if !dex_classes.contains(imp) {
                bail!("Missing service class {imp} in Android DEX.");
            }
        }
    }

    // Subtract services accounted for by `ExactKotlinAars.json`, checking exact match on each.
    let mut remaining_services = services.clone();
    for (svc, expected_impls) in &kaars.services {
        let Some(found) = remaining_services.get_mut(svc) else {
            bail!(
                "Missing service descriptor META-INF/services/{svc} expected by {RECEIPT_ASSET}."
            );
        };
        for imp in expected_impls {
            let Some(pos) = found.iter().position(|x| x == imp) else {
                bail!("META-INF/services/{svc} is missing provider {imp} expected by {RECEIPT_ASSET}.");
            };
            found.remove(pos);
        }
        if found.is_empty() {
            remaining_services.remove(svc);
        }
    }

    // Verify merged manifest components digest when `ExactKotlinAars.json` records one.
    let pass_components = if let Some(expected_hex) = &kaars.components {
        let got = components.map(|h| hex(&h));
        if got.as_deref() != Some(expected_hex.as_str()) {
            bail!(
                "Android manifest components disagree with {RECEIPT_ASSET} (expected {expected_hex}, got {:?}).",
                got
            );
        }
        None
    } else {
        components
    };

    if modules.is_some() {
        // When both Exact modules and Kotlin AARs are present and Kotlin AARs modified components
        // or resources, ExactKotlinAars.json already verified the merged resources & components;
        // still verify any remaining Exact-module services and ExactKeep.json required classes.
        if kaars.components.is_none() && kaars.resources.is_none() && kaars.services.is_empty() {
            return crate::native_views::check_release_class(
                dex_classes,
                modules,
                resource_inventory,
                notice_digest,
                pass_components,
                &remaining_services,
                keep,
            );
        }
        return Ok(());
    }

    crate::native_views::check_release_class(
        dex_classes,
        None,
        resource_inventory,
        notice_digest,
        pass_components,
        &remaining_services,
        keep,
    )
}
