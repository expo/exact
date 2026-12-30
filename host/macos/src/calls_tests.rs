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
        selected && swift.contains("exact_app_libraries_install(worker, exact_app_libraries())")
    );
    let (selected, swift) = links(&MacosAppConfig {
        app_code: false,
        ..config
    });
    assert!(!selected && !swift.contains("exact_app_libraries"));
    assert!(!swift.contains("dlopen"));
}

#[test]
fn app_c_and_swift_coexist_with_app_ts_and_enforce_minimum_os_and_declared_sources() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
    write(
        "app.contract",
        "component App:\n  resource fast = quick(2) as shape string\n  resource slow = script(3) as shape string\n  view:\n    column:\n      text fast\n      text slow\n",
    );
    write(
        "app.c",
        "EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"quick\");\n",
    );
    write(
        "app.ts",
        "export function script(n: number): string { return `${n}`; }\n",
    );
    let plan = crate::build::compile_app_plan(dir.path()).unwrap().0;
    let config = MacosAppConfig::load(dir.path()).unwrap();
    assert!(config.app_code);
    assert!(compile(&plan, dir.path(), &config, false, false)
        .unwrap()
        .is_some());

    // Source exported by app.c but absent from app.contract is refused.
    write(
        "app.c",
        "EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"quick\", \"typo\");\n",
    );
    let extra = compile(&plan, dir.path(), &config, false, false).unwrap_err();
    assert!(
        extra.contains("typo") && extra.contains("app.contract"),
        "{extra}"
    );
    fs::remove_file(dir.path().join("app.c")).unwrap();

    // Swift is refused below macOS 15.0 and coexists with app.ts when host.macos.minimumOS >= 15.0.
    write(
        "app.swift",
        "let exactApp = exactExport(Notes.self, \"quick\")\n",
    );
    let config_14 = MacosAppConfig::load(dir.path()).unwrap();
    assert!(config_14.app_code);
    let min_err = compile(&plan, dir.path(), &config_14, false, false).unwrap_err();
    assert!(
        min_err.contains("host.macos.minimumOS") && min_err.contains("15.0"),
        "{min_err}"
    );
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.swift","name":"Swift"},"host":{"macos":{"minimumOS":"15.0"}}}"#,
    );
    let config_15 = MacosAppConfig::load(dir.path()).unwrap();
    assert!(config_15.app_code);
    assert!(compile(&plan, dir.path(), &config_15, false, false)
        .unwrap()
        .is_some());
}
