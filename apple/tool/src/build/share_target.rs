//! A text share reaches the app as a route (LLP 1172.016 E1, E10).
use super::*;
use exact_apple_stamp::plist::{share_group, Entitlements, PlistOptions};
use serde_json::{json, Value};

pub(super) const EXTENSION: &str = "PlugIns/ExactShare.appex";

fn prefix(target: &Value) -> String {
    let name = exact_core_route::encode_uri_component(target["params"]["text"].as_str().unwrap());
    format!("{}?{name}=", target["action"].as_str().unwrap())
}

pub(crate) fn check(
    manifest: &Value,
    plan: &exact_plan::Plan,
    standalone: bool,
) -> std::result::Result<(), String> {
    let_or_return!(Some(target) = manifest.get("share_target") => Ok(()));
    let refuse = |why: &str| {
        format!(
            "The iOS share extension needs {why}. \
             Remove `share_target` from app.json to build the app alone."
        )
    };
    reject_if!(!standalone || publication::supports_multiple_scenes(plan) =>
        refuse("a standalone, single-window app without collections, Canvas drawers or worlds"));
    let action = target["action"].as_str().unwrap_or_default();
    reject_if!(!action.starts_with('/') || action.starts_with("//") ||
        action.contains(['?', '#', '\\']) || action.chars().any(char::is_control) =>
        refuse("a local share_target.action path without a query or fragment"));
    let params = target["params"].as_object();
    reject_if!(target.get("method").is_some_and(|m| m != "GET")
        || target.get("enctype").is_some_and(|e| e != "application/x-www-form-urlencoded")
        || target.get("apple").is_some()
        || !params.is_some_and(|p| p.len() == 1) || !target["params"]["text"].is_string() =>
        refuse("GET with only share_target.params.text and no share_target.apple overrides"));
    reject_if!(exact_core_route::route_table(plan).matches_pattern(action).is_none() =>
        refuse("a share_target.action that matches a declared route and its published pages"));
    let name = &target["params"]["text"];
    let probe = format!("{}a%2Bb", prefix(target));
    exact_core_route::canonical_url(plan, Some(&probe)).map_err(|e| {
        refuse(&format!(
            "a text query parameter on {action}. Read searchParam(top(nav), {name}) on that route. {e}"
        ))
    })?;
    Ok(())
}

pub(super) fn link(manifest: &Value, id: &str, registry: &mut String, sources: &mut Vec<PathBuf>) {
    let_or_return!(Some(target) = manifest.get("share_target") => ());
    sources.group("share", &["Inbox", "Receive"]);
    *registry += &format!(
        "let shareGroup = {:?}\nlet sharePrefix = {:?}\n",
        share_group(id),
        prefix(target)
    );
}

pub(super) fn info(opts: &PlistOptions, app: &Entitlements) -> Value {
    json!({
        "CFBundleIdentifier": format!("{}.share", opts.bundle_id),
        "CFBundleName": "ExactShare",
        "CFBundleDisplayName": opts.display_name.as_ref().unwrap_or(&opts.bundle_name),
        "CFBundlePackageType": "XPC!",
        "CFBundleExecutable": "ExactShare",
        "CFBundleShortVersionString": opts.short_version,
        "CFBundleVersion": opts.build_version,
        "MinimumOSVersion": opts.minimum_os,
        "UIDeviceFamily": opts.device_family,
        "ExactShareGroup": app.application_groups[0],
        "NSExtension": {
            "NSExtensionPointIdentifier": "com.apple.share-services",
            "NSExtensionPrincipalClass": "ExactShare.Controller",
            "NSExtensionAttributes": {
                "NSExtensionActivationRule": {"NSExtensionActivationSupportsText": true}
            }
        }
    })
}

pub fn check_handler(
    manifest: &Value,
    dir: &Path,
    compile: bool,
) -> std::result::Result<(), String> {
    handler(manifest, dir, compile).map(drop)
}

/// Keep the extension's entry independent of the window's imports and grants (LLP 1172.016 E2).
pub(crate) fn handler(
    manifest: &Value,
    dir: &Path,
    compile: bool,
) -> std::result::Result<Option<Vec<u8>>, String> {
    use exact_js_ts_build::{build_with_hoisted_packages, compile_to_ibc, BuildMode, BuildRequest};
    let target = &manifest["share_target"];
    let Some(name) = target.get("handle") else {
        return Ok(None);
    };
    let field = &target["params"]["text"];
    let refuse = |why: &str| {
        format!(
            "Export {name} from share.ts for share_target.handle. {why} \
             Remove `share_target.handle` from app.json to save every share."
        )
    };
    let Some(export) = name.as_str().filter(|s| !s.is_empty() && !s.contains('\0')) else {
        return Err(refuse("Use a nonempty function name."));
    };
    if field.as_str().is_none_or(|s| s.contains('\0')) {
        return Err(refuse(
            "Give params.text a field name without a null character.",
        ));
    }
    if !dir.join("share.ts").is_file() {
        return Err(refuse("Place share.ts beside app.contract."));
    }
    if !compile {
        return Ok(None);
    }
    let types = format!(
        r#"
export type ShareReply =
  | {{outcome: "done" | "refused", message: string}}
  | {{outcome: "open", message: null}};
export type TypeScriptSources = {{
  {name}: (share: {{ {field}: string }}) => ShareReply | Promise<ShareReply>
}};
"#
    );
    let bundle = build_with_hoisted_packages(&BuildRequest {
        app_dir: dir,
        entry_file: "share.ts",
        contract_dts: &types,
        expected_sources: &[export.into()],
        dep_root: None,
        grants: Default::default(),
        mode: BuildMode::Release,
    })
    .map_err(|e| refuse(&e.to_string()))?;
    if bundle.needs_host_capabilities() {
        return Err(refuse(
            "Use only local computation. Return open for work that needs the app.",
        ));
    }
    compile_to_ibc(&bundle)
        .map(Some)
        .map_err(|e| refuse(&e.to_string()))
}

fn link_handler(ctx: &swift_link::SwiftLinkInputs<'_>, args: &mut Vec<String>) -> Result<()> {
    let dir = ctx.out.join("share-runtime");
    let target = catalogue::target(ctx.options.simulator);
    let mut recipe = rust_archive_in(
        target,
        dir.to_str().ok_or("invalid share path")?,
        "exact-apple-session",
    );
    recipe.extend(strings(&[
        "--features",
        "share-handler",
        "--message-format=json-render-diagnostics",
    ]));
    let cargo = catalogue::device_cargo(&root(), &dir, &mut recipe)?;
    let archive = core_product::run_archive(cargo, &recipe, "exact_apple_session")?;
    let sources = root().join("apple/share");
    args.extend(strings(&[
        "-import-objc-header",
        &sources.join("Handle.h").display().to_string(),
        &sources.join("Handle.swift").display().to_string(),
        &archive.display().to_string(),
        "-Xlinker",
        "-dead_strip",
    ]));
    Ok(())
}

pub(super) fn package(
    ctx: &swift_link::SwiftLinkInputs<'_>,
    opts: &PlistOptions,
    app: &Entitlements,
) -> Result<()> {
    let bundle = ctx.bundle.join(EXTENSION);
    fs::create_dir_all(&bundle)?;
    let mut info = info(opts, app);
    let mut args = swift_link::optimized_module("ExactShare", "5", ctx.sdk, ctx.triple);
    if let Some(code) = ctx.share_bytecode {
        let target = &ctx.manifest.json["share_target"];
        info["ExactShareHandler"] = target["handle"].clone();
        info["ExactShareField"] = target["params"]["text"].clone();
        fs::write(bundle.join("share.ibc"), code)?;
        link_handler(ctx, &mut args)?;
    } else {
        args.push(
            root()
                .join("apple/share/Direct.swift")
                .display()
                .to_string(),
        );
    }
    let plist = bundle.join("Info.plist");
    fs::write(&plist, serde_json::to_vec(&info).unwrap())?;
    run(
        "/usr/bin/plutil",
        &strings(&["-convert", "binary1", &plist.display().to_string()]),
    )?;
    source_paths(&mut args, ctx.swift_cache_root, ctx.sdk);
    args.extend(strings(&[
        "-application-extension",
        "-emit-executable",
        "-Xlinker",
        "-e",
        "-Xlinker",
        "_NSExtensionMain",
    ]));
    let executable = bundle.join("ExactShare");
    for file in ["Inbox", "Controller"] {
        args.push(
            root()
                .join(format!("apple/share/{file}.swift"))
                .display()
                .to_string(),
        );
    }
    args.extend(["-o".into(), executable.display().to_string()]);
    let simulator = ctx.options.simulator;
    let extension = app.share_extension();
    let sections = swift_link::entitle_simulator(&mut args, &bundle, simulator, &extension)?;
    run_swift(&args, ctx.swift_cache_root)?;
    sections.remove()?;
    run(
        "xcrun",
        &strings(&["strip", &executable.display().to_string()]),
    )?;
    if simulator {
        publication::sign_simulator(&bundle)?;
    }
    Ok(())
}

pub(super) fn signing_inputs(
    out: &Path,
    app: &Entitlements,
) -> Result<BTreeMap<PathBuf, Entitlements>> {
    let mut extensions = BTreeMap::new();
    let file = out.join("share-entitlements.plist");
    if !app.application_groups.is_empty() {
        let extension = app.share_extension();
        fs::write(file, extension.plist(false))?;
        extensions.insert(EXTENSION.into(), extension);
    } else if file.try_exists()? {
        fs::remove_file(file)?;
    }
    Ok(extensions)
}
