use super::*;
use std::fs;

fn app(files: &[(&str, &str)]) -> (tempfile::TempDir, Plan, MacosAppConfig) {
    let app = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(app.path().join(name), text).unwrap();
    write(
        "app.contract",
        "component App:\n  resource fast = quick(2) as shape string\n  resource slow = script(3) as shape string\n  view:\n    column:\n      text fast\n      text slow\n",
    );
    write("app.rs", "struct A;\n\nexact_app::export!(A: quick);\n");
    write(
        "app.ts",
        "export function script(n: number): string {\n  return `${n}`;\n}\n",
    );
    for (name, text) in files {
        write(name, text);
    }
    let plan = crate::build::compile_app_plan(app.path()).unwrap().0;
    let config = MacosAppConfig::load(app.path()).unwrap();
    (app, plan, config)
}

#[test]
fn app_ts_answers_what_app_rs_does_not() {
    let (app, plan, config) = app(&[]);
    let build = |config: &_| compile(&plan, app.path(), config, false, false);
    assert!(build(&config).unwrap().is_some());

    fs::remove_file(app.path().join("app.ts")).unwrap();
    let missing = build(&config).unwrap_err();
    assert!(
        missing.starts_with("Missing app.ts for script."),
        "{missing}"
    );

    let both = "struct A;\n\nexact_app::export!(A: quick, script);\n";
    fs::write(app.path().join("app.rs"), both).unwrap();
    assert_eq!(build(&config), Ok(None));
}

#[test]
fn a_source_that_both_files_answer_is_refused() {
    let both = "export const quick = (n: number) => `${n}`;\nexport const script = quick;\n";
    let (app, plan, config) = app(&[("app.ts", both)]);
    let refusal = compile(&plan, app.path(), &config, false, false).unwrap_err();
    assert_eq!(
        refusal,
        "app.rs and app.ts both answer `quick`. Remove it from one of them."
    );
}

#[test]
fn app_rs_is_refused_where_it_cannot_run() {
    let (app, plan, mut config) = app(&[]);
    let refusal =
        |config: &_, origin| compile(&plan, app.path(), config, origin, false).unwrap_err();
    config.store = true;
    assert!(refusal(&config, false).contains("without host.macos.store"));
    config.store = false;
    fs::write(app.path().join("delivery.json"), "{}").unwrap();
    assert!(refusal(&config, false).contains("Remove delivery.json."));
}

#[test]
fn only_an_app_with_app_rs_links_a_library() {
    let (_app, plan, config) = app(&[]);
    let links = |config: &_| {
        // A development host of its own, for an app that the shared one cannot open.
        let mut development = crate::select::select_for_plan(&plan, config, false);
        development.archive_plan.ibex_carrier = true;
        let swift = crate::build::emit_links(&development).1;
        assert!(swift.contains("let hasAppCode"));
        let selected = crate::select::select_for_plan(&plan, config, true);
        (
            selected.archive_plan.app_code,
            crate::build::emit_links(&selected).1,
        )
    };
    let (selected, swift) = links(&config);
    assert!(
        selected
            && swift.contains(
                "func loadAppCodeLibraries() -> UnsafeRawPointer? { exact_app_libraries() }"
            )
            && swift.contains("exact_app_libraries_install(worker, loadAppCodeLibraries())")
    );
    let (selected, swift) = links(&MacosAppConfig {
        app_code: false,
        ..config
    });
    assert!(!selected && !swift.contains("exact_app_libraries"));
    assert!(!swift.contains("dlopen"));
}

#[test]
fn app_c_and_swift_coexist_with_app_ts_and_main_apps_are_never_refused() {
    // 1. app.c and app.swift coexist with app.ts and enforce host.macos.minimumOS for Swift.
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
    write(
        "app.contract",
        "component App:\n  resource fast = quick(2) as shape string\n  resource slow = script(3) as shape string\n  view:\n    column:\n      text fast\n      text slow\n",
    );
    write("app.c", "EXACT_EXPORT(App, quick, iosOnly);\n");
    write(
        "helpers.ts",
        "export function script(n: number): string { return `${n}`; }\n",
    );
    write("app.ts", "export * from './helpers';\n");
    let plan = crate::build::compile_app_plan(dir.path()).unwrap().0;
    let config = MacosAppConfig::load(dir.path()).unwrap();
    assert!(config.app_code);
    let provider = compile_mapped(&plan, dir.path(), None, &config, false, false, None).unwrap();
    assert!(provider.ibc.is_some() && provider.uses_app_code);

    // Duplicate exported through `export *` in app.ts is refused.
    write(
        "helpers.ts",
        "export function quick(n: number): string { return `${n}`; }\nexport function script(n: number): string { return `${n}`; }\n",
    );
    let dup = compile(&plan, dir.path(), &config, false, false).unwrap_err();
    assert_eq!(
        dup,
        "app.c and app.ts both answer `quick`. Remove it from one of them."
    );
    write(
        "helpers.ts",
        "export function script(n: number): string { return `${n}`; }\n",
    );
    fs::remove_file(dir.path().join("app.c")).unwrap();

    // Swift is refused below macOS 14.0 and coexists with app.ts at default macOS 14.0+.
    write(
        "app.swift",
        "let exactApp = exactExport(Notes.self, \"quick\")\n",
    );
    let mut config_13 = MacosAppConfig::load(dir.path()).unwrap();
    config_13.minimum_os = "13.0".to_owned();
    let min_err = compile(&plan, dir.path(), &config_13, false, false).unwrap_err();
    assert!(
        min_err.contains("host.macos.minimumOS") && min_err.contains("14.0"),
        "{min_err}"
    );
    let config_14 = MacosAppConfig::load(dir.path()).unwrap();
    assert!(compile(&plan, dir.path(), &config_14, false, false)
        .unwrap()
        .is_some());

    // 2. Parity group for apps that built on main: app.rs alone, app.ts alone, both, platform
    // condition, preview (unused compiled code sets `uses_app_code = false`), and macOS widget.
    let parity = tempfile::tempdir().unwrap();
    let pwrite = |name: &str, text: &str| fs::write(parity.path().join(name), text).unwrap();
    pwrite(
        "app.json",
        r#"{"app":{"id":"dev.exact.parity","name":"Parity"}}"#,
    );
    pwrite(
        "app.contract",
        "component App:\n  resource fast = quick(2) as shape string\n  resource slow = script(3) as shape string\n  view:\n    column:\n      text fast\n      text slow\n\ncomponent StaticPreview:\n  view:\n    text \"preview\"\n",
    );
    // app.ts alone (with `export *`)
    pwrite(
        "helpers.ts",
        "export function quick(n: number): string { return `${n}`; }\nexport function script(n: number): string { return `${n}`; }\n",
    );
    pwrite("app.ts", "export * from './helpers';\n");
    let full_plan = crate::build::compile_app_plan(parity.path()).unwrap().0;
    let ts_only_cfg = MacosAppConfig::load(parity.path()).unwrap();
    let ts_only = compile_mapped(
        &full_plan,
        parity.path(),
        None,
        &ts_only_cfg,
        false,
        false,
        None,
    )
    .unwrap();
    assert!(ts_only.ibc.is_some() && !ts_only.uses_app_code);

    // app.rs alone (also declaring extra `iosOnly` and `widgetFeed` sources)
    fs::remove_file(parity.path().join("app.ts")).unwrap();
    pwrite(
        "app.rs",
        "struct A;\nexact_app::export!(A: quick, script, iosOnly, widgetFeed);\n",
    );
    let rs_only_cfg = MacosAppConfig::load(parity.path()).unwrap();
    let rs_only = compile_mapped(
        &full_plan,
        parity.path(),
        None,
        &rs_only_cfg,
        false,
        false,
        None,
    )
    .unwrap();
    assert!(rs_only.ibc.is_none() && rs_only.uses_app_code);

    // Preview using zero app sources: passes AND `uses_app_code == false` (not built/linked).
    let preview_plan =
        contract::compile("component StaticPreview:\n  view:\n    text \"preview\"\n").unwrap();
    let preview_res = compile_mapped(
        &preview_plan,
        parity.path(),
        None,
        &rs_only_cfg,
        false,
        false,
        None,
    )
    .unwrap();
    assert!(preview_res.ibc.is_none() && !preview_res.uses_app_code);

    // Platform-conditioned contract where macOS calls only `script` (in app.ts) while `app.rs`
    // only exports `iosOnly`: passes AND `uses_app_code == false`.
    pwrite("app.rs", "struct A;\nexact_app::export!(A: iosOnly);\n");
    pwrite(
        "app.ts",
        "export function script(n: number): string { return `${n}`; }\n",
    );
    let mac_subset = contract::compile(
        "component App:\n  resource slow = script(3) as shape string\n  view:\n    text slow\n",
    )
    .unwrap();
    let subset_res = compile_mapped(
        &mac_subset,
        parity.path(),
        None,
        &rs_only_cfg,
        false,
        false,
        None,
    )
    .unwrap();
    assert!(subset_res.ibc.is_some() && !subset_res.uses_app_code);

    // macOS widget with a refresh source beside app.rs + app.ts.
    pwrite(
        "app.json",
        r#"{"app":{"id":"dev.exact.parity","name":"Parity"},"widgets":[{"kind":"reading","families":["systemSmall"],"component":"Reading","props":"Props","refresh":"entries","preview":{"title":""}}]}"#,
    );
    pwrite(
        "app.rs",
        "struct A;\nexact_app::export!(A: quick, iosOnly);\n",
    );
    pwrite(
        "app.ts",
        "export function entries() { return [{ date: 1, props: { title: 'w' } }]; }\n",
    );
    pwrite(
        "app.contract",
        r#"type Props = { title: string }
component App:
  resource fast = quick(2) as shape string
  view:
    text fast
component Reading:
  props:
    title: string
  view:
    text title
"#,
    );
    let widget_plan = crate::build::compile_app_plan(parity.path()).unwrap().0;
    let widgets = exact_apple_tool::mac_widgets::select(parity.path(), &widget_plan).unwrap();
    assert!(widgets.as_ref().is_some_and(|w| w.has_refresh()));
    let widget_res = compile_mapped(
        &widget_plan,
        parity.path(),
        None,
        &rs_only_cfg,
        false,
        false,
        widgets.as_ref(),
    )
    .unwrap();
    assert!(widget_res.uses_app_code);
}

#[cfg(target_os = "macos")]
#[test]
fn external_c_header_is_watched_by_macos_dev_even_after_a_failed_first_build() {
    let outer = tempfile::tempdir().unwrap();
    let shared = outer.path().join("shared");
    let app_dir = outer.path().join("app");
    let work_dir = outer.path().join("work");
    let bundle = outer.path().join("Dev.app");
    fs::create_dir_all(&shared).unwrap();
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&work_dir).unwrap();
    let header = shared.join("h.h");
    fs::write(&header, "#define BROKEN syntax_error_here(\n").unwrap();
    fs::write(
        app_dir.join("app.contract"),
        "component App:\n  resource g = greeting() as shape string\n  view:\n    text g\n",
    )
    .unwrap();
    fs::write(
        app_dir.join("app.c"),
        r#"#include "exact_types.h"
#include "../shared/h.h"
typedef struct { int unused; } App;
static void greeting(App *a, exact_call *call) {
    (void)a;
    int x = BROKEN; (void)x;
    exact_answer_greeting(call, exact_str_lit("ok"));
}
EXACT_EXPORT(App, greeting);
"#,
    )
    .unwrap();

    let target = format!("{}-apple-darwin", std::env::consts::ARCH);
    let make_code = || app_code::Build {
        app: &app_dir,
        manifest: &serde_json::Value::Null,
        work: work_dir.clone(),
        target: &target,
        minimum: "14.0",
        plan: None,
    };

    // 1. Broken external header fails the first build, yet `c_headers` already records it.
    let mut inputs = app_code::c_headers(&app_dir, &target, "14.0");
    let first = crate::build::bundle_app_code(Some(make_code()), &bundle, Some(&mut inputs));
    assert!(
        first.is_err(),
        "broken external header must fail first build"
    );
    let canon_header = header.canonicalize().unwrap();
    assert!(
        inputs.iter().any(|p| p == &canon_header),
        "external header must be watched even after failed first build: {inputs:?}"
    );

    // 2. Fixing the external header lets the next build succeed and continues watching it.
    fs::write(&header, "#define BROKEN 42\n").unwrap();
    inputs.clear();
    crate::build::bundle_app_code(Some(make_code()), &bundle, Some(&mut inputs)).unwrap();
    assert!(bundle.join(app_code::BUNDLED).is_file());
    assert!(
        inputs.iter().any(|p| p == &canon_header),
        "external header must remain watched after successful build: {inputs:?}"
    );
}

#[test]
fn direct_only_and_unused_source_app_rs_stay_used_and_non_rust_direct_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.macdirect","name":"MacDirect"},"host":{"macos":{"minimumOS":"15.0"}}}"#,
    );
    write(
        "app.contract",
        "component App:\n  resource s = score() as shape number\n  view:\n    text `${s}`\n",
    );
    let plan = crate::build::compile_app_plan(dir.path()).unwrap().0;

    for header in [
        "exact_app::export!(direct: best);\nfn best() -> f64 { 1.0 }\n",
        "exact_app::export!(App: iosOnly; best);\nfn best() -> f64 { 1.0 }\n",
    ] {
        write("app.rs", header);
        write("app.ts", "export function score(): number { return 1; }\n");
        let config = MacosAppConfig::load(dir.path()).unwrap();
        let unused = compile_mapped(&plan, dir.path(), None, &config, false, false, None).unwrap();
        assert!(
            !unused.uses_app_code,
            "unused app.rs without direct import should be skipped"
        );

        write(
            "app.ts",
            "import { best } from 'exact:app';\nexport function score(): number { return best(); }\n",
        );
        let used = compile_mapped(&plan, dir.path(), None, &config, false, false, None).unwrap();
        assert!(
            used.uses_app_code && used.ibc.is_some(),
            "app.rs whose direct function app.ts imports must stay built and linked"
        );
    }
    fs::remove_file(dir.path().join("app.rs")).unwrap();

    // app.c direct functions stay built and linked on macOS just like app.rs.
    write(
        "app.c",
        "EXACT_EXPORT_DIRECT(best);\nstatic double best(void) { return 1.0; }\n",
    );
    let config = MacosAppConfig::load(dir.path()).unwrap();
    let used_c = compile_mapped(&plan, dir.path(), None, &config, false, false, None).unwrap();
    assert!(
        used_c.uses_app_code && used_c.ibc.is_some(),
        "app.c exporting a direct function must stay built and linked"
    );
    fs::remove_file(dir.path().join("app.c")).unwrap();

    // app.swift direct functions stay built and linked on macOS just like app.rs and app.c.
    write(
        "app.swift",
        "func best() -> Double { 1.0 }\nlet exactApp = exactExport(direct: \"best\")\n",
    );
    let config = MacosAppConfig::load(dir.path()).unwrap();
    let used_swift = compile_mapped(&plan, dir.path(), None, &config, false, false, None).unwrap();
    assert!(
        used_swift.uses_app_code && used_swift.ibc.is_some(),
        "app.swift exporting a direct function must stay built and linked"
    );
    fs::remove_file(dir.path().join("app.swift")).unwrap();

    // `code.swift.infoPlist` and `code.swift.entitlements` merge into macOS Info.plist and
    // entitlements plist cleanly.
    write(
        "app.json",
        r#"{
            "app":{"id":"dev.exact.macswift","name":"MacSwift"},
            "code":{
                "swift":{
                    "infoPlist":{"NSBluetoothAlwaysUsageDescription":"Talk to sensors"},
                    "entitlements":{"com.apple.security.device.bluetooth":true}
                }
            }
        }"#,
    );
    let swift_cfg = MacosAppConfig::load(dir.path()).unwrap();
    let plist_xml = crate::plist::render_info_plist(&swift_cfg).unwrap();
    assert!(
        plist_xml.contains("NSBluetoothAlwaysUsageDescription")
            && plist_xml.contains("Talk to sensors"),
        "{plist_xml}"
    );
    let ent_xml = crate::plist::module_entitlements_with_extra(
        &Default::default(),
        &swift_cfg.bundle_id,
        false,
        &[],
        &swift_cfg.swift_entitlements,
    );
    assert!(
        ent_xml.contains("<key>com.apple.security.device.bluetooth</key><true/>"),
        "{ent_xml}"
    );

    // Overlapping `code.swift.{infoPlist, entitlements}` must never emit duplicate `<key>`s.
    write(
        "app.json",
        r#"{
            "app":{"id":"dev.exact.macswift","name":"MacSwift"},
            "host":{"macos":{"appTransportSecurity":{"allowsLocalNetworking":true}}},
            "code":{
                "swift":{
                    "infoPlist":{
                        "NSAppTransportSecurity":{"NSAllowsArbitraryLoads":true}
                    },
                    "entitlements":{
                        "com.apple.security.application-groups":["group.dev.exact.extra"],
                        "keychain-access-groups":["$(AppIdentifierPrefix)dev.exact.shared"]
                    }
                }
            }
        }"#,
    );
    let overlap_cfg = MacosAppConfig::load(dir.path()).unwrap();
    let overlap_plist = crate::plist::render_info_plist(&overlap_cfg).unwrap();
    assert_eq!(
        overlap_plist
            .matches("<key>NSAppTransportSecurity</key>")
            .count(),
        1,
        "duplicate NSAppTransportSecurity key:\n{overlap_plist}"
    );
    let overlap_ent = crate::plist::bundle_entitlements_with_extra(
        &Default::default(),
        &overlap_cfg.bundle_id,
        false,
        &["group.dev.exact.base"],
        Some(&overlap_cfg.bundle_id),
        &overlap_cfg.swift_entitlements,
    );
    assert_eq!(
        overlap_ent
            .matches("<key>com.apple.security.application-groups</key>")
            .count(),
        1,
        "duplicate application-groups key:\n{overlap_ent}"
    );
    assert_eq!(
        overlap_ent
            .matches("<key>keychain-access-groups</key>")
            .count(),
        1,
        "duplicate keychain-access-groups key:\n{overlap_ent}"
    );
    assert!(
        overlap_ent.contains("group.dev.exact.base"),
        "{overlap_ent}"
    );
    assert!(
        overlap_ent.contains("group.dev.exact.extra"),
        "{overlap_ent}"
    );
    assert!(overlap_ent.contains("dev.exact.shared"), "{overlap_ent}");
}
