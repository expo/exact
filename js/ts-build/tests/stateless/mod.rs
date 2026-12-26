//! What the driver and the bytecode compiler admit in calls without state (LLP 1207 D3).

use super::{driver_output, resolve_tools_or_skip, run_driver};
use exact_js_ts_build::{BuildMode, BuildRequest};
use serde_json::{json, Value};
use std::{fs, path::Path};

const STRING_SOURCE: &str = "export interface TypeScriptSources { run(): string }";

fn request(app: &Path, dts: &str, stateless: bool) -> Value {
    json!({
        "app_dir": app, "sources": ["run"], "contract_dts": dts,
        "dev": false, "skip_typecheck": false, "stateless_native": stateless
    })
}

#[test]
fn seeded_only_stateless_bytecode_admits_computed_keys() {
    use exact_js_ts_build::{app_bytecode, native_product, PublicEnv};
    if resolve_tools_or_skip("stateless keys").is_none() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    let package = app.path().join("node_modules/lookup");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("index.ts"),
        r#"
        export function run(key: string) {
            const table: Record<string, number> = { [key]: 1 };
            table[key] += 2;
            return table[key];
        }
    "#,
    )
    .unwrap();
    fs::write(
        app.path().join("app.ts"),
        "export {run} from './node_modules/lookup/index'",
    )
    .unwrap();
    let req = BuildRequest {
        app_dir: app.path(),
        entry_file: "app.ts",
        contract_dts: "export interface TypeScriptSources { run(key: string): number }",
        expected_sources: &["run".into()],
        dep_root: None,
        grants: Default::default(),
        mode: BuildMode::Release,
    };
    for actor in [false, true] {
        let refusal = native_product(&req, &PublicEnv::default(), actor).unwrap_err();
        assert!(refusal.message.contains("[<dynamic>]"), "{refusal}");
    }
    let env = PublicEnv::default();
    let compile = |release| {
        exact_js_ts_build::calls::compile(
            req.app_dir,
            req.contract_dts,
            req.expected_sources,
            release,
            &env,
        )
    };
    let shared = [
        app_bytecode(
            req.app_dir,
            req.contract_dts,
            req.expected_sources,
            req.mode,
        ),
        compile(true),
        compile(false),
        exact_js_ts_build::calls::compile_windows(
            req.app_dir,
            req.contract_dts,
            req.expected_sources,
            true,
            &env,
        ),
    ];
    for result in shared {
        let refusal = result.unwrap_err();
        assert!(refusal.contains("[<dynamic>]"), "{refusal}");
    }
    for kept in [None, Some(&Default::default())] {
        let hostless = exact_js_ts_build::calls::compile_hostless(
            req.app_dir,
            req.contract_dts,
            req.expected_sources,
            &env,
            kept,
        )
        .unwrap();
        assert!(hostless.starts_with(b"XSC1"));
    }
    let ibc = exact_js_ts_build::calls::compile_app(
        req.app_dir,
        req.contract_dts,
        req.expected_sources,
        true,
        &env,
        &[],
    )
    .unwrap();
    assert!(ibc.starts_with(b"XSC1"));
    let [esm, manifest, hex] = driver_output(request(req.app_dir, req.contract_dts, true)).unwrap();
    assert!(esm.is_none());
    assert!(hex.unwrap().starts_with("58534331"));
    let manifest: Value = serde_json::from_str(&manifest.unwrap()).unwrap();
    assert_eq!(manifest["runtime_keys"]["node_modules/lookup"], 3);
}

#[test]
fn seeded_a_package_random_call_stays_in_the_stateless_artifact() {
    if resolve_tools_or_skip("package random call").is_none() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    let package = app.path().join("node_modules/dice");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("index.ts"),
        "export function roll(): number { return Math.random(); }",
    )
    .unwrap();
    let build = |grants: &str, stateless: bool| {
        fs::write(
            app.path().join("app.ts"),
            format!("import {{roll}} from './node_modules/dice/index';\n{grants}\nexport function run() {{ return roll(); }}"),
        )
        .unwrap();
        driver_output(request(
            app.path(),
            "export interface TypeScriptSources { run(): number }",
            stateless,
        ))
        .unwrap()
    };
    let granted = "export const grants = 'crypto.random';";
    let [esm, manifest, hex] = build(granted, true);
    // Other hosts read the ESM and raw bytecode, and their admission refuses the call.
    assert!(esm.is_none(), "{esm:?}");
    assert!(hex.unwrap().starts_with("58534331"));
    let manifest: Value = serde_json::from_str(&manifest.unwrap()).unwrap();
    assert_eq!(manifest["runtime_keys"]["node_modules/dice"], 1);
    for (grants, stateless) in [(granted, false), ("", true)] {
        let [esm, _, hex] = build(grants, stateless).map(Option::unwrap);
        assert!(esm.contains("may not read `Math.random`"), "{esm}");
        assert!(hex.starts_with("49424330"));
    }
}

#[test]
fn seeded_view_comparison_keeps_shared_output() {
    if resolve_tools_or_skip("view comparison").is_none() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    fs::write(
        app.path().join("app.ts"),
        r#"export function run(a: unknown) {
            return ArrayBuffer.isView(a) && a.constructor.name === "Uint8Array";
        }"#,
    )
    .unwrap();
    let mut request = json!({
        "app_dir": app.path(), "sources": ["run"],
        "contract_dts": "export type TypeScriptSources = {run: typeof import('./app').run};",
        "dev": false, "skip_typecheck": false
    });
    let shared = run_driver(request.clone()).unwrap();
    assert!(shared[0].contains(".constructor.name"));
    assert!(shared[2].starts_with("49424330"));
    request["stateless_native"] = true.into();
    let native = run_driver(request).unwrap();
    assert_eq!(native, shared);
}

#[test]
fn spread_resolves_a_browser_name_across_package_boundaries() {
    if resolve_tools_or_skip("spread across origins").is_none() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    let package = app.path().join("node_modules/slides");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("index.ts"),
        "export const frames = ['a', 'b'];",
    )
    .unwrap();
    let run = |binding: &str, stateless: bool| {
        fs::write(
            app.path().join("app.ts"),
            format!(
                "{binding}\nexport function run() {{ return [...frames].reverse().join(''); }}"
            ),
        )
        .unwrap();
        run_driver(request(app.path(), STRING_SOURCE, stateless))
    };
    for stateless in [false, true] {
        let error = run("declare const frames: string[];", stateless).unwrap_err();
        assert_eq!(error["code"], "contract-ts-admission", "{error}");
        assert!(
            error["message"].as_str().unwrap().contains("`frames`"),
            "{error}"
        );
        let [esm, _, _] = run(
            "import {frames} from './node_modules/slides/index';",
            stateless,
        )
        .unwrap();
        assert!(esm.contains("...frames"), "{esm}");
    }
}

#[test]
fn browser_exports_replace_only_an_unbundled_default() {
    if resolve_tools_or_skip("package conditions").is_none() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    let pkg = app.path().join("node_modules/choice");
    fs::create_dir_all(&pkg).unwrap();
    let write = |name, text: &str| fs::write(pkg.join(name), text).unwrap();
    let exports = r#"{"exports":{"browser":"./browser.ts","default":"./default.ts"}}"#;
    write("package.json", exports);
    let main = "import {value} from 'choice'; export function run(): string {return value}";
    fs::write(app.path().join("app.ts"), main).unwrap();
    let build = |browser: &str, default: &str, stateless| {
        write("browser.ts", browser);
        write("default.ts", default);
        run_driver(request(app.path(), STRING_SOURCE, stateless))
    };
    let portable = "export const value = 'portable'";
    let node = "// @ts-ignore\nimport {sep} from 'node:path'; export const value: string = sep";
    let dom = "export const value: string = (globalThis as any).window.name";

    // A default that bundles keeps its implementation.
    assert!(build(dom, portable, true).unwrap()[0].contains("portable"));

    assert!(build(portable, node, true).unwrap()[0].contains("portable"));
    let first = build(portable, node, false).unwrap_err();
    assert_eq!(first["code"], "contract-ts-bundle");
    let before = first["message"].as_str().unwrap();
    assert!(before.contains("node:path"));

    let prefix = format!("{before}\nThe build with browser exports also failed.\n");
    for (browser, cause) in [
        ("export const value = 42", "TS2322"),
        (dom, "globalThis.window"),
    ] {
        let err = build(browser, node, true).unwrap_err();
        let message = err["message"].as_str().unwrap();
        assert_eq!(err["code"], first["code"]);
        let Some(retry) = message.strip_prefix(&prefix) else {
            panic!("{message:?} should start with {prefix:?}");
        };
        assert!(retry.contains(cause), "{retry}");
    }
    // Two failed bundles need only one list of missing imports.
    let missing = node.replace("node:path", "node:os");
    assert_eq!(build(&missing, node, true), Err(first));
}

/// The file grant selects the host's file sender, so it travels only with a bundle that can
/// send a file.
#[test]
fn a_file_grant_travels_with_a_bundle_that_sends_a_file() {
    use exact_js_ts_build::build_with_default_tools;
    if resolve_tools_or_skip("file grant").is_none() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    let req = BuildRequest {
        app_dir: app.path(),
        entry_file: "app.ts",
        contract_dts: "export interface TypeScriptSources { send(path: string): number }",
        expected_sources: &["send".into()],
        dep_root: None,
        grants: Default::default(),
        mode: BuildMode::Release,
    };
    let compiled = |statement: &str| {
        let source = format!(
            r#"export const grants = `fs.read app:/tmp
net.fetch https://api.example.test`;
import {{ fetch }} from "exact:http";
export function send(path: string): number {{
    const url = "https://api.example.test/x";
    {statement}
}}"#,
        );
        std::fs::write(app.path().join("app.ts"), source).unwrap();
        let built = build_with_default_tools(&req).unwrap();
        exact_js_ts_build::compile_to_ibc(&built).unwrap()
    };
    let bytes = compiled(r#"return fetch(url, { method: "PUT", body: path }).status;"#);
    assert!(bytes.ends_with(b"net.fetch https://api.example.test"));
    let file = compiled(
        r#"// @ts-expect-error A range counts bytes.
    fetch(url, { method: "PUT", exactBodyFrom: { path, start: "5" } });
    return fetch(url, { method: "PUT", exactBodyFrom: { path, start: 5 } }).status;"#,
    );
    assert!(file.ends_with(b"net.fetch https://api.example.test\nfs.read app:/tmp"));
}
