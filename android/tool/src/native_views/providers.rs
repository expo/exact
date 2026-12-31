use super::{
    app_icon, bluetooth, clipboard, contacts, device, language_model, local, local_auth,
    local_network, location, notifications, passkeys, photos, protocol, scanner, sign_in,
    BundleContribution, ModuleSchema, Result, Target, TypeRef,
};
use std::{borrow::Cow, collections::BTreeMap, path::Path};

/// The schema of a standard provider that asks for a permission.
pub(super) fn permitted(
    plan: &exact_plan::Plan,
    id: &str,
    root: &Path,
) -> Result<(ModuleSchema, String)> {
    let (schema, mut permission) = granted(plan, id, root)?;
    let permission = permission
        .pop()
        .ok_or_else(|| format!("Missing permission declaration in {id}"))?;
    Ok((schema, permission))
}

/// `writeImage` opens a file as the host's `image` does. The app's Kotlin module cannot see the
/// host's internal class, so it compiles the same file in the package's own name.
pub(super) fn clipboard_sources(schema: &ModuleSchema) -> Vec<(&'static str, Cow<'static, str>)> {
    let mut sources: Vec<_> = clipboard::android_sources(schema)
        .into_iter()
        .map(|(name, source)| (name, Cow::Borrowed(source)))
        .collect();
    if schema
        .operations
        .iter()
        .any(|op| op.name == clipboard::WRITE_IMAGE || op.name == local::clipboard::READ_IMAGE)
    {
        let files =
            include_str!("../../../hybrid/app/src/main/java/exact/android/images/AppFiles.kt");
        let package = format!("package {}", clipboard::KOTLIN_PACKAGE);
        let files = files.replacen("package exact.android.images", &package, 1);
        sources.push(("ClipboardFiles.kt", files.into()));
    }
    sources
}

/// Drops the types that no linked slice uses.
pub(super) fn retain_reached(schema: &mut ModuleSchema) {
    let slices: Vec<_> = schema.slices.iter().map(|s| s.name.as_str()).collect();
    let types = exact_module_schema::codegen::reachable_types(schema, &slices);
    let shapes = types.shapes.into_iter().cloned().collect();
    schema.enums = types.enums.into_iter().cloned().collect();
    schema.shapes = shapes;
}

/// The schema of a standard provider and the permissions that the linked calls ask for. The app
/// must grant its capabilities and explain the requests.
pub(super) fn granted(
    plan: &exact_plan::Plan,
    id: &str,
    root: &Path,
) -> Result<(ModuleSchema, Vec<String>)> {
    let mut schema = match local::provider_interface(id) {
        app_icon::ID => local::app_icon_provider(plan, id),
        clipboard::PACKAGE_ID => {
            local::clipboard_provider(plan, id, clipboard::schema(), Target::Android)
        }
        contacts::PACKAGE_ID => local::contacts_provider(plan, id, contacts::schema()),
        device::PACKAGE_ID => local::device_provider(plan, id, device::schema()),
        local_auth::PACKAGE_ID => local::local_auth_provider(plan, id, local_auth::schema()),
        local_network::PACKAGE_ID => {
            local::local_network_provider(plan, id, local_network::schema())
        }
        bluetooth::PACKAGE_ID => bluetooth::linked(plan, id),
        location::PACKAGE_ID => local::location_provider(plan, id, location::schema()),
        notifications::PACKAGE_ID => local::reminder_provider(plan, id, notifications::schema()),
        passkeys::PACKAGE_ID => local::passkeys_provider(plan, id, passkeys::schema()),
        photos::PACKAGE_ID => local::photos_provider(plan, id, photos::schema()),
        sign_in::PACKAGE_ID => {
            local::sign_in_provider(plan, id, sign_in::schema(), Target::Android)
        }
        scanner::ID => local::scanner::linked(plan),
        local::age_range::PACKAGE_ID => local::age_range::android(plan, id),
        local::vision::PACKAGE_ID => local::vision::linked(plan, id),
        language_model::ID => local::language_model::linked(plan, id),
        _ => {
            exact_core_plan::native_tables::reads_audio_level(plan, local::reads_level)?;
            local::recording_schema(plan, id, exact_pkg_media::schema(), Target::Android)
        }
    }?;
    let config = crate::hybrid_verify::app_config(root)?;
    let contributions = schema.slices.iter().flat_map(|slice| &slice.contributions);
    let mut permissions: Vec<String> = Vec::new();
    for entry in contributions {
        if let BundleContribution::AndroidPermission { name } = entry {
            if !contract::Manifest::requires_android_permission(&config, &schema.package_id, name) {
                continue;
            }
            // The location provider asks only for the first of its two.
            if permissions.is_empty()
                || matches!(
                    schema.package_id.as_str(),
                    local::media::PACKAGE_ID | bluetooth::PACKAGE_ID
                ) && !permissions.contains(name)
            {
                permissions.push(name.clone());
            }
        }
    }
    for grant in schema.slices.iter().flat_map(|slice| &slice.grants) {
        if let exact_module_schema::GrantSpec::Capability { name } = grant {
            reject_if!(!local::approves(&config, name) =>
                "Add {name} to app.json grants for {id}");
        }
    }
    for permission in &permissions {
        reject_if!(!config["permissions"][permission].as_str().is_some_and(|v| !v.trim().is_empty()) =>
            "Explain {permission} in app.json permissions for {id}");
    }
    // The app call codec represents optional fields as option values.
    let results = schema.shapes.iter_mut().flat_map(|shape| &mut shape.fields);
    let arguments = schema.operations.iter_mut().flat_map(|op| &mut op.args);
    for field in results.chain(arguments) {
        if field.optional && !matches!(field.ty, TypeRef::Option { .. }) {
            field.ty = TypeRef::Option {
                inner: Box::new(field.ty.clone()),
            };
        }
        field.optional = false;
    }
    Ok((schema, permissions))
}

pub(super) fn passkey_sources(schema: &ModuleSchema) -> Result<BTreeMap<&str, &'static str>> {
    let mut sources = BTreeMap::new();
    for slice in &schema.slices {
        let paths = slice
            .adapter_sources(Target::Android)
            .ok_or("Missing Android passkey sources")?;
        for path in paths {
            let name = path
                .strip_prefix("android/")
                .ok_or("Expected an Android source")?;
            let source = match name {
                "Details.kt" => passkeys::ANDROID_DETAILS,
                "Request.kt" => passkeys::ANDROID_REQUEST,
                "Passkeys.kt" => passkeys::ANDROID_SOURCE,
                "Immediate.kt" => passkeys::ANDROID_IMMEDIATE,
                "Standard.kt" => passkeys::ANDROID_STANDARD,
                "Capabilities.kt" => passkeys::ANDROID_CAPABILITIES,
                "Support.kt" => passkeys::ANDROID_SUPPORT,
                _ => return Err(format!("Unknown passkey source {path}")),
            };
            sources.insert(name, source);
        }
    }
    Ok(sources)
}

/// The server's OAuth client, which the identity token names as its audience.
pub(super) fn google_client(config: &serde_json::Value) -> Result<String> {
    let key = sign_in::GOOGLE_SERVER_CLIENT_ID_KEY;
    let id = config["config"][sign_in::PACKAGE_ID][key]
        .as_str()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "Set {key} under config[\"{}\"] in app.json to the client ID of your server",
                sign_in::PACKAGE_ID
            )
        })?;
    Ok(format!(
        "package {}\n\ninternal const val SERVER_CLIENT_ID = {}\n",
        sign_in::KOTLIN_PACKAGE,
        protocol::literal(id)?
    ))
}
