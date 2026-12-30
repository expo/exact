use super::*;
use crate::Build;
use exact_op::Verdict;
use serde_json::json;
use std::fs;
use std::path::Path;

const SIMPLE_CONTRACT: &str = r#"component App:
  resource greeting = greeting() as shape string
  view:
    text greeting
"#;

const SIMPLE_APP_RS: &str = r#"use exact_app::Error;

#[derive(Default)]
struct Simple;

exact_app::export!(Simple: greeting);

impl Simple {
    async fn greeting(&self) -> Result<String, Error> {
        Ok("hello from rust".into())
    }
}
"#;

const SIMPLE_MANIFEST: &str = r#"{"app":{"id":"dev.exact.testapp","name":"TestApp"}}"#;

fn write_app(
    dir: &Path,
    manifest: &str,
    contract: &str,
    app_rs: Option<&str>,
    app_ts: Option<&str>,
) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("app.json"), manifest).unwrap();
    fs::write(dir.join("app.contract"), contract).unwrap();
    if let Some(rs) = app_rs {
        fs::write(dir.join("app.rs"), rs).unwrap();
    } else {
        let _ = fs::remove_file(dir.join("app.rs"));
    }
    if let Some(ts) = app_ts {
        fs::write(dir.join("app.ts"), ts).unwrap();
    } else {
        let _ = fs::remove_file(dir.join("app.ts"));
    }
}

fn check_diagnostics(app: &Path) -> Vec<exact_diag::Diagnostic> {
    let mut session = contract::CompileSession::default();
    crate::admission::check_session(&app.join("app.contract"), &mut session)
}

fn first_message(diags: &[exact_diag::Diagnostic]) -> String {
    diags.first().map(|d| d.message.clone()).unwrap_or_default()
}

#[test]
fn parse_fetch_grants_handles_valid_rules_and_refuses_local_network_and_bad_syntax() {
    let manifest = json!({
        "grants": [
            "clipboard.write",
            "net.fetch self",
            "net.fetch http://127.0.0.1:4799",
            "net.fetch https://api.example.com:443",
            "net.fetch https://*.example.com",
            "net.fetch https:"
        ]
    });
    let parsed = parse_fetch_grants(&manifest).expect("valid grants");
    assert_eq!(parsed.rules.len(), 5);
    assert_eq!(parsed.rules[0].target, RuleTarget::SelfOrigin);
    assert_eq!(parsed.rules[0].methods, None);
    assert_eq!(
        parsed.rules[1].target,
        RuleTarget::Origin("http://127.0.0.1:4799".into())
    );
    assert_eq!(
        parsed.rules[2].target,
        RuleTarget::Origin("https://api.example.com".into())
    );
    assert!(matches!(
        parsed.rules[3].target,
        RuleTarget::Subdomains { ref host, .. } if host == "example.com"
    ));
    assert_eq!(parsed.rules[4].target, RuleTarget::Scheme("https:".into()));
    assert_eq!(
        parsed.csp_origins,
        vec![
            "http://127.0.0.1:4799",
            "https://api.example.com",
            "https://*.example.com",
            "https:",
        ]
    );

    let local_err =
        parse_fetch_grants(&json!({"grants": ["net.fetch local-network"]})).unwrap_err();
    assert!(local_err.contains("local-network"), "{local_err}");

    let bad_self = parse_fetch_grants(&json!({"grants": ["net.fetch self bogus"]})).unwrap_err();
    assert!(bad_self.contains("net.fetch self"), "{bad_self}");

    assert!(parse_fetch_grants(&json!({"grants": ["net.fetch not-a-url"]})).is_err());
}

#[test]
fn check_wasm_accepts_valid_library_and_refuses_bad_imports_or_exports() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    write_app(
        &app,
        SIMPLE_MANIFEST,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        None,
    );
    let CompiledCode::Plain(wasm) =
        compile_code(&app, None, false, None, &mut Path::canonicalize).unwrap()
    else {
        panic!("expected plain wasm for app.rs");
    };
    check_plain_wasm(&wasm, Language::Rust).expect("valid compiled app.rs wasm");

    assert!(check_plain_wasm(b"not wasm", Language::Rust).is_err());

    // Minimal valid empty wasm module: fails memory count check.
    let empty_wasm = b"\x00asm\x01\x00\x00\x00";
    let err = check_plain_wasm(empty_wasm, Language::Rust).unwrap_err();
    assert!(err.contains("0 WebAssembly memories"), "{err}");

    // Module with one memory and disallowed import env.log: () -> ().
    let mut bad_import = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
    // Type section (id 1): 1 func type () -> ()
    bad_import.extend([1, 4, 1, 0x60, 0, 0]);
    // Import section (id 2): 1 import "env"."log" func type 0
    bad_import.extend([2, 11, 1, 3, b'e', b'n', b'v', 3, b'l', b'o', b'g', 0x00, 0]);
    // Memory section (id 5): 1 memory min 1
    bad_import.extend([5, 3, 1, 0x00, 1]);
    let err = check_plain_wasm(&bad_import, Language::Rust).unwrap_err();
    assert!(err.contains("env.log"), "{err}");

    // Module with one memory and no exports: fails required exports check.
    let mut missing_exports = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
    missing_exports.extend([5, 3, 1, 0x00, 1]);
    let err = check_plain_wasm(&missing_exports, Language::Rust).unwrap_err();
    assert!(err.contains("does not export `memory`"), "{err}");
}

#[test]
fn standalone_app_rs_builds_in_dev_and_release_without_app_ts_and_preloads_wasm() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    let manifest = json!({
        "app": { "id": "dev.exact.standalone", "name": "Standalone" },
        "grants": ["net.fetch http://127.0.0.1:4799"],
        "host": {
            "web": {
                "csp": { "connect-src": ["https://extra.example"] }
            }
        }
    })
    .to_string();
    write_app(&app, &manifest, SIMPLE_CONTRACT, Some(SIMPLE_APP_RS), None);

    for (name, development) in [("dev", true), ("release", false)] {
        let out = temp.path().join(name);
        let env = crate::build(&Build {
            app: app.clone(),
            out: out.clone(),
            development,
            fragment: None,
        });
        assert_eq!(env.verdict, Verdict::Pass, "{name}: {env:?}");

        let html = fs::read_to_string(out.join("index.html")).unwrap();
        let assets: Vec<String> = fs::read_dir(out.join("assets"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let wasm = assets
            .iter()
            .find(|n| n.starts_with("app.") && n.ends_with(".wasm"))
            .expect("content-addressed .wasm asset");
        let carrier = assets
            .iter()
            .find(|n| n.starts_with("exact-library.") && n.ends_with(".mjs"))
            .expect("content-addressed carrier asset");
        let entry = assets
            .iter()
            .find(|n| n.starts_with("app.") && n.ends_with(".mjs"))
            .expect("content-addressed entry module");

        let wasm_bytes = fs::read(out.join("assets").join(wasm)).unwrap();
        assert!(wasm_bytes.starts_with(b"\x00asm"));
        let entry_js = fs::read_to_string(out.join("assets").join(entry)).unwrap();
        assert!(entry_js.contains("compileStreaming"), "{entry_js}");
        assert!(entry_js.contains(wasm), "{entry_js}");
        assert!(entry_js.contains(carrier), "{entry_js}");

        if !development {
            assert!(
                html.contains(&format!(
                    r#"<link rel="preload" as="fetch" href="/assets/{wasm}" crossorigin>"#
                )),
                "{name} html missing wasm preload: {html}"
            );
            assert!(
                html.contains(&format!(
                    r#"<link rel="modulepreload" href="/assets/{carrier}">"#
                )),
                "{name} html missing carrier modulepreload: {html}"
            );
        }
        let policy = env.result["head_policies"]["index.html"]
            .as_str()
            .unwrap_or_default();
        assert!(policy.contains("'wasm-unsafe-eval'"), "{name}: {policy}");
        assert!(policy.contains("http://127.0.0.1:4799"), "{name}: {policy}");
    }

    let check = check_diagnostics(&app);
    assert!(check.is_empty(), "check_session failed: {check:?}");
}

#[test]
fn a_page_closes_the_library_of_a_login_that_ends() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    let account = include_str!("../tests/auth-cookie/app.contract");
    let declare = "component Notebook:\n";
    assert!(account.contains(declare));
    let contract = account.replacen(
        declare,
        "component Notebook:\n  resource compiled = compiled() as shape string\n",
        1,
    );
    let manifest = include_str!("../tests/auth-cookie/app.json");
    let ts = "export function compiled(): string { return 'from ts'; }\n";
    let rs = SIMPLE_APP_RS.replace("greeting", "compiled");
    for (rs, ts, closes) in [(Some(rs.as_str()), None, 1), (None, Some(ts), 0)] {
        write_app(&app, manifest, &contract, rs, ts);
        let out = temp.path().join(closes.to_string());
        let built = crate::build(&Build {
            app: app.clone(),
            out: out.clone(),
            development: true,
            fragment: None,
        });
        assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
        let html = fs::read_to_string(out.join("index.html")).unwrap();
        let fence = html.split_once("function accountFence(").unwrap().1;
        let fence = fence.split_once("function accountFenceTurn(").unwrap().0;
        assert_eq!(fence.matches("m['exact:close']?.()").count(), closes);
    }
}

#[test]
fn coexistence_partitions_sources_and_refuses_overlap_or_missing() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    let contract = r#"component App:
  resource greeting = greeting() as shape string
  resource subtitle = subtitle() as shape string
  view:
    column:
      text greeting
      text subtitle
"#;
    let app_ts = "export function subtitle(): string { return 'from ts'; }\n";
    write_app(
        &app,
        SIMPLE_MANIFEST,
        contract,
        Some(SIMPLE_APP_RS),
        Some(app_ts),
    );

    let out = temp.path().join("ok");
    let env = crate::build(&Build {
        app: app.clone(),
        out: out.clone(),
        development: true,
        fragment: None,
    });
    assert_eq!(env.verdict, Verdict::Pass, "{env:?}");
    let check = check_diagnostics(&app);
    assert!(check.is_empty(), "coexistence check failed: {check:?}");

    // Overlap: both app.ts and app.rs export `greeting`.
    let overlap_ts =
        "export function greeting(): string { return 'dup'; }\nexport function subtitle(): string { return 'from ts'; }\n";
    write_app(
        &app,
        SIMPLE_MANIFEST,
        contract,
        Some(SIMPLE_APP_RS),
        Some(overlap_ts),
    );
    let out_overlap = temp.path().join("overlap");
    let env = crate::build(&Build {
        app: app.clone(),
        out: out_overlap,
        development: true,
        fragment: None,
    });
    assert_eq!(env.verdict, Verdict::Findings);
    let msg = first_message(&env.findings);
    assert!(
        msg.contains("greeting") && msg.contains("both"),
        "expected overlap refusal naming greeting: {msg}"
    );
    let check_msg = first_message(&check_diagnostics(&app));
    assert!(
        check_msg.contains("greeting") && check_msg.contains("both"),
        "check overlap refusal: {check_msg}"
    );

    // Missing: neither app.ts nor app.rs exports `subtitle`.
    let missing_ts = "export function unrelated(): string { return 'x'; }\n";
    write_app(
        &app,
        SIMPLE_MANIFEST,
        contract,
        Some(SIMPLE_APP_RS),
        Some(missing_ts),
    );
    let out_missing = temp.path().join("missing");
    let env = crate::build(&Build {
        app: app.clone(),
        out: out_missing,
        development: true,
        fragment: None,
    });
    assert_eq!(env.verdict, Verdict::Findings);
    let msg = first_message(&env.findings);
    assert!(
        msg.contains("subtitle") && msg.contains("Neither"),
        "expected missing refusal naming subtitle: {msg}"
    );
    let check_msg = first_message(&check_diagnostics(&app));
    assert!(
        check_msg.contains("subtitle") && check_msg.contains("Neither"),
        "check missing refusal: {check_msg}"
    );

    // Standalone app.rs missing `subtitle`.
    write_app(&app, SIMPLE_MANIFEST, contract, Some(SIMPLE_APP_RS), None);
    let check_msg = first_message(&check_diagnostics(&app));
    assert!(
        check_msg.contains("subtitle"),
        "standalone missing refusal: {check_msg}"
    );
}

#[test]
fn refuses_unsupported_features_with_app_rs() {
    let temp = tempfile::tempdir().unwrap();

    // 1. delivery.json
    let app = temp.path().join("delivery");
    write_app(
        &app,
        SIMPLE_MANIFEST,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        None,
    );
    fs::write(app.join("delivery.json"), r#"{"version":1}"#).unwrap();
    let msg = first_message(&check_diagnostics(&app));
    assert!(msg.contains("delivery.json"), "delivery refusal: {msg}");
    let env = crate::build(&Build {
        app: app.clone(),
        out: temp.path().join("out-delivery"),
        development: true,
        fragment: None,
    });
    assert_eq!(env.verdict, Verdict::Findings);

    // 2. dataActor (without app.ts and with app.ts)
    let actor_manifest = json!({
        "app": { "id": "dev.exact.actor", "name": "Actor" },
        "dataActor": { "sources": ["greeting"] }
    })
    .to_string();
    let app = temp.path().join("actor");
    write_app(
        &app,
        &actor_manifest,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        None,
    );
    let msg = first_message(&check_diagnostics(&app));
    assert!(msg.contains("dataActor"), "dataActor refusal: {msg}");
    write_app(
        &app,
        &actor_manifest,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        Some("export function greeting(): string { return 'hi'; }\n"),
    );
    let msg = first_message(&check_diagnostics(&app));
    assert!(msg.contains("dataActor"), "dataActor+ts refusal: {msg}");

    // 3. rust.module
    let rust_mod_manifest = json!({
        "app": { "id": "dev.exact.rmod", "name": "RMod" },
        "rust": { "module": { "package": "demo" } }
    })
    .to_string();
    let app = temp.path().join("rust-mod");
    write_app(
        &app,
        &rust_mod_manifest,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        None,
    );
    let msg = first_message(&check_diagnostics(&app));
    assert!(msg.contains("rust.module"), "rust.module refusal: {msg}");

    // 4. modules: ["app-sources"]
    let owned_manifest = json!({
        "app": { "id": "dev.exact.owned", "name": "Owned" },
        "modules": ["app-sources"]
    })
    .to_string();
    let app = temp.path().join("owned");
    write_app(
        &app,
        &owned_manifest,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        None,
    );
    let msg = first_message(&check_diagnostics(&app));
    assert!(msg.contains("app-sources"), "app-sources refusal: {msg}");

    // 5. collection
    let collection_contract = r#"type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)
component App:
  resource greeting = greeting() as shape string
  view:
    text greeting
"#;
    let app = temp.path().join("collection");
    write_app(
        &app,
        SIMPLE_MANIFEST,
        collection_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    let msg = first_message(&check_diagnostics(&app));
    assert!(msg.contains("collection"), "collection refusal: {msg}");

    // 6. render=build route reading pure app.rs resource now bakes natively at build time!
    let build_route_contract = r#"routes nav:
  home "/" render=build
component App:
  resource greeting = greeting() as shape string
  view:
    text greeting
"#;
    let app = temp.path().join("build-route");
    write_app(
        &app,
        SIMPLE_MANIFEST,
        build_route_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    let diags = check_diagnostics(&app);
    assert!(
        diags.is_empty(),
        "pure render=build app.rs should pass: {diags:?}"
    );

    // 7. notfound render=build route NOT reading app.rs IS allowed alongside a client route!
    let client_plus_404 = r#"routes nav:
  home "/" render=client
  notfound render=build
component App:
  state n = 0
  resource greeting = greeting() as shape string
  action bump:
    n = n + 1
  view:
    column:
      if top(nav).name == "notfound":
        text "not found"
      else:
        text greeting
        button "Bump" press=bump
"#;
    let app = temp.path().join("client-plus-404");
    write_app(
        &app,
        SIMPLE_MANIFEST,
        client_plus_404,
        Some(SIMPLE_APP_RS),
        None,
    );
    let diags = check_diagnostics(&app);
    assert!(
        diags.is_empty(),
        "notfound render=build not reading app.rs should pass: {diags:?}"
    );

    // 8. snapshot web.url_states reading pure app.rs now bakes natively at build time!
    let snap_manifest = json!({
        "app": { "id": "dev.exact.snap", "name": "Snap" },
        "web": { "url_states": ["/"], "snapshots": {} }
    })
    .to_string();
    let app = temp.path().join("snapshot");
    write_app(
        &app,
        &snap_manifest,
        build_route_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    let diags = check_diagnostics(&app);
    assert!(
        diags.is_empty(),
        "pure snapshot app.rs should pass: {diags:?}"
    );
}

#[test]
fn build_time_app_rs_folds_pure_answers_and_refuses_http_clock_and_state() {
    let temp = tempfile::tempdir().unwrap();

    // 1. Pure render=build route folds native app.rs answer into static HTML with 0 Wasm.
    let build_contract = r#"routes nav:
  home "/" render=build
component App:
  resource greeting = greeting() as shape string
  view:
    text greeting testId="msg"
"#;
    let pure_app = temp.path().join("pure-build");
    write_app(
        &pure_app,
        SIMPLE_MANIFEST,
        build_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    let pure_out = temp.path().join("pure-out");
    let built = crate::build(&Build {
        app: pure_app.clone(),
        out: pure_out.clone(),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
    let html = fs::read_to_string(pure_out.join("index.html")).unwrap();
    assert!(html.contains("hello from rust"), "{html}");
    let has_wasm = pure_out
        .join("assets")
        .read_dir()
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .any(|e| e.path().extension().is_some_and(|ext| ext == "wasm"));
    assert!(!has_wasm, "pure baked render=build should emit zero wasm");

    // 2. Pure web.url_states snapshot folds native app.rs answer into static HTML.
    let snap_manifest = json!({
        "app": { "id": "dev.exact.snap", "name": "Snap" },
        "web": { "url_states": ["/"], "snapshots": {} }
    })
    .to_string();
    let snap_app = temp.path().join("snap-build");
    write_app(
        &snap_app,
        &snap_manifest,
        build_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    let snap_out = temp.path().join("snap-out");
    let built = crate::build(&Build {
        app: snap_app,
        out: snap_out.clone(),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
    let snap_html = fs::read_to_string(snap_out.join("index.html")).unwrap();
    assert!(snap_html.contains("hello from rust"), "{snap_html}");

    // 3. render=build source that sends HTTP (even if caught!) is refused.
    let http_rs = r#"use exact_app::{http, Error};
#[derive(Default)]
struct HttpApp;
exact_app::export!(HttpApp: greeting);
impl HttpApp {
    async fn greeting(&self) -> Result<String, Error> {
        let _ = http::get("http://127.0.0.1:9/live").send().await;
        Ok("silent fallback".into())
    }
}
"#;
    let http_app = temp.path().join("http-build");
    write_app(
        &http_app,
        SIMPLE_MANIFEST,
        build_contract,
        Some(http_rs),
        None,
    );
    let built = crate::build(&Build {
        app: http_app,
        out: temp.path().join("http-out"),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(
        msg.contains("HTTP request") && msg.contains("greeting"),
        "expected HTTP refusal: {msg}"
    );

    // 4. render=build source that reads the native system clock is refused.
    let clock_rs = r#"use exact_app::Error;
use std::time::{SystemTime, UNIX_EPOCH};
#[derive(Default)]
struct ClockApp;
exact_app::export!(ClockApp: greeting);
impl ClockApp {
    async fn greeting(&self) -> Result<String, Error> {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        Ok(format!("sec-{secs}"))
    }
}
"#;
    let clock_app = temp.path().join("clock-build");
    write_app(
        &clock_app,
        SIMPLE_MANIFEST,
        build_contract,
        Some(clock_rs),
        None,
    );
    let built = crate::build(&Build {
        app: clock_app,
        out: temp.path().join("clock-out"),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(
        msg.contains("system clock") && msg.contains("SystemTime"),
        "expected clock refusal: {msg}"
    );

    // 5. render=build source that keeps state across calls is refused.
    let state_rs = r#"use exact_app::Error;
use std::cell::Cell;
#[derive(Default)]
struct StateApp { n: Cell<u32> }
exact_app::export!(StateApp: greeting);
impl StateApp {
    async fn greeting(&self) -> Result<String, Error> {
        let next = self.n.get() + 1;
        self.n.set(next);
        Ok(format!("call-{next}"))
    }
}
"#;
    let state_app = temp.path().join("state-build");
    write_app(
        &state_app,
        SIMPLE_MANIFEST,
        build_contract,
        Some(state_rs),
        None,
    );
    let built = crate::build(&Build {
        app: state_app,
        out: temp.path().join("state-out"),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(
        msg.contains("state") && msg.contains("greeting"),
        "expected state refusal: {msg}"
    );

    // 6. Contract exactTime() source is refused on web.url_states and never fixed silently on render=build.
    let contract_clock = r#"routes nav:
  home "/" render=build
type Clock = { epochAtZero: number }
component App:
  resource clock = exactTime() as shape Clock
  resource stamped = stamp(clock.epochAtZero) as shape string
  view:
    text stamped testId="stamped"
"#;
    let stamp_rs = r#"use exact_app::Error;
#[derive(Default)]
struct StampApp;
exact_app::export!(StampApp: stamp);
impl StampApp {
    async fn stamp(&self, t: f64) -> Result<String, Error> {
        Ok(format!("at-{t}"))
    }
}
"#;
    let snap_clock_app = temp.path().join("snap-clock");
    write_app(
        &snap_clock_app,
        &snap_manifest,
        contract_clock,
        Some(stamp_rs),
        None,
    );
    let built = crate::build(&Build {
        app: snap_clock_app,
        out: temp.path().join("snap-clock-out"),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(
        msg.contains("stamp") && msg.contains("clock"),
        "expected snapshot clock refusal: {msg}"
    );

    // On render=build (non-snapshot), `stamp(clock.epochAtZero)` stays live in Wasm and is NOT
    // silently baked as "at-0".
    let live_clock_app = temp.path().join("live-clock");
    write_app(
        &live_clock_app,
        SIMPLE_MANIFEST,
        contract_clock,
        Some(stamp_rs),
        None,
    );
    let live_clock_out = temp.path().join("live-clock-out");
    let built = crate::build(&Build {
        app: live_clock_app,
        out: live_clock_out.clone(),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
    let live_html = fs::read_to_string(live_clock_out.join("index.html")).unwrap();
    assert!(
        !live_html.contains("at-0"),
        "exactTime()-tainted source must not be silently fixed to 0: {live_html}"
    );

    // 7. Mixed render=build app (like Caltrain): fixed source folds into HTML while dynamic
    //    source stays live in compiled Wasm.
    let mixed_contract = r#"routes nav:
  home "/" render=build
component App:
  state station = "mv"
  resource fixedTitle = fixedTitle() as shape string
  resource board = board(station) as shape string
  action chooseSf:
    station = "sf"
  view:
    column:
      text fixedTitle testId="title"
      text board testId="board"
      button "SF" press=chooseSf
"#;
    let mixed_rs = r#"use exact_app::Error;
#[derive(Default)]
struct MixedApp;
exact_app::export!(MixedApp: fixedTitle, board);
impl MixedApp {
    async fn fixed_title(&self) -> Result<String, Error> {
        Ok("Caltrain Corridor".into())
    }
    async fn board(&self, station: String) -> Result<String, Error> {
        Ok(format!("Board:{station}"))
    }
}
"#;
    let mixed_app = temp.path().join("mixed-build");
    write_app(
        &mixed_app,
        SIMPLE_MANIFEST,
        mixed_contract,
        Some(mixed_rs),
        None,
    );
    let mixed_out = temp.path().join("mixed-out");
    let built = crate::build(&Build {
        app: mixed_app,
        out: mixed_out.clone(),
        development: false,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
    let mixed_html = fs::read_to_string(mixed_out.join("index.html")).unwrap();
    assert!(mixed_html.contains("Caltrain Corridor"), "{mixed_html}");
    let has_mixed_wasm = mixed_out
        .join("assets")
        .read_dir()
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| e.path().extension().is_some_and(|ext| ext == "wasm"));
    assert!(
        has_mixed_wasm,
        "mixed app must still emit wasm for dynamic board(station)"
    );

    // 8. Closed pure routed app (like duo-lab, without render=build) folds via fold_app_code.
    let closed_contract = r#"routes nav:
  tab home "/"
component App:
  resource greeting = greeting() as shape string
  view:
    text greeting
"#;
    let closed_app = temp.path().join("closed-routed");
    write_app(
        &closed_app,
        SIMPLE_MANIFEST,
        closed_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    let compiled = contract::compile_path(&closed_app.join("app.contract")).unwrap();
    let folded = crate::rust_snapshot::fold_app_code(&closed_app, &compiled)
        .unwrap()
        .expect("closed pure app.rs should fold");
    assert!(exact_core_plan::app_sources(&folded).is_empty());
}

#[test]
fn dev_session_caches_wasm_across_contract_edits_and_rebuilds_on_app_rs_edit() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    write_app(
        &app,
        SIMPLE_MANIFEST,
        SIMPLE_CONTRACT,
        Some(SIMPLE_APP_RS),
        None,
    );

    let mut session = crate::DevSession::default();
    let build = |session: &mut crate::DevSession, name: &str| {
        crate::build_dev(
            &Build {
                app: app.clone(),
                out: temp.path().join(name),
                development: true,
                fragment: None,
            },
            session,
        )
    };

    let first = build(&mut session, "b1");
    assert_eq!(first.verdict, Verdict::Pass, "{first:?}");
    assert_eq!(session.app_code_builds(), 1);
    let wasm1: String = fs::read_dir(temp.path().join("b1/assets"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with(".wasm"))
        .unwrap();

    // Edit app.contract only -> app.rs must not recompile.
    let edited_contract = SIMPLE_CONTRACT.replace(
        "text greeting",
        "column:\n      text greeting\n      text \"extra\"",
    );
    fs::write(app.join("app.contract"), &edited_contract).unwrap();
    let second = build(&mut session, "b2");
    assert_eq!(second.verdict, Verdict::Pass, "{second:?}");
    assert_eq!(session.app_code_builds(), 1);

    // Broken contract then fixed contract -> cache is preserved.
    fs::write(
        app.join("app.contract"),
        "component Broken:\n  view:\n    ???\n",
    )
    .unwrap();
    let broken = build(&mut session, "b3");
    assert_eq!(broken.verdict, Verdict::Findings);
    fs::write(app.join("app.contract"), &edited_contract).unwrap();
    let recovered = build(&mut session, "b4");
    assert_eq!(recovered.verdict, Verdict::Pass, "{recovered:?}");
    assert_eq!(session.app_code_builds(), 1);

    // Edit app.rs -> recompiles and changes content-addressed .wasm filename.
    let edited_rs = SIMPLE_APP_RS.replace("hello from rust", "edited in rust");
    fs::write(app.join("app.rs"), &edited_rs).unwrap();
    let fifth = build(&mut session, "b5");
    assert_eq!(fifth.verdict, Verdict::Pass, "{fifth:?}");
    assert_eq!(session.app_code_builds(), 2);
    let wasm5: String = fs::read_dir(temp.path().join("b5/assets"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with(".wasm"))
        .unwrap();
    assert_ne!(wasm1, wasm5);

    // Edit a file that app.rs includes -> recompiles too.
    let with_part = format!("{edited_rs}\nconst _: &str = include_str!(\"part.txt\");\n");
    fs::write(app.join("app.rs"), &with_part).unwrap();
    for (part, builds, out) in [("one", 3, "b7"), ("two", 4, "b8"), ("two", 4, "b9")] {
        fs::write(app.join("part.txt"), part).unwrap();
        let out = build(&mut session, out);
        assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
        assert_eq!(session.app_code_builds(), builds, "{part}");
    }

    // Compiler error in app.rs -> refused with web.app-code diagnostic ID.
    fs::write(
        app.join("app.rs"),
        "exact_app::export!(Broken: greeting);\nfn bad() { let x: u32 = \"nope\"; }\n",
    )
    .unwrap();
    let err = build(&mut session, "b6");
    assert_eq!(err.verdict, Verdict::Findings);
    assert_eq!(err.findings[0].id, crate::diagnostic::APP_CODE.name);
}

#[test]
fn generated_module_round_trips_all_types_and_maps_shape_and_unknown_failures() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    let manifest = json!({
        "app": { "id": "dev.exact.types", "name": "Types" },
        "grants": ["net.fetch http://allowed.test"]
    })
    .to_string();
    let contract = r#"type Pair = { label: string, count: number }
type Bundle = {
  n: number,
  b: bool,
  s: string,
  opt: string?,
  items: number[],
  pair: Pair,
}

type Odd = { __proto__: string }

component App:
  state flag = true
  state textVal = "hi"
  state optVal: string? = some("opt")
  state nums: number[] = [1, 2]
  resource pairVal = makePair() as shape Pair
  resource oddVal = odd() as shape Odd
  resource echoed = echo(42, flag, textVal, optVal, nums, pairVal) as shape Bundle
  mutation slowWrite as shape string
  mutation crashNow as shape string
  mutation blockedNet as shape string
  action runWrite:
    send slowWrite = writeSlow()
  action runCrash:
    send crashNow = crash()
  action runBlocked:
    send blockedNet = blocked()
  view:
    text echoed.s
"#;
    let app_rs = r#"use exact_app::{http, Error};
use exact_types::{Bundle, Odd, Pair};

#[derive(Default)]
struct TypesApp;

exact_app::export!(TypesApp: makePair, odd, echo, writeSlow, crash, blocked);

impl TypesApp {
    async fn make_pair(&self) -> Result<Pair, Error> {
        Ok(Pair {
            label: "init".into(),
            count: 1.0,
        })
    }

    async fn odd(&self) -> Result<Odd, Error> {
        Ok(Odd {
            _proto_: "own".into(),
        })
    }

    async fn echo(
        &self,
        n: f64,
        b: bool,
        s: String,
        opt: Option<String>,
        items: Vec<f64>,
        pair: Pair,
    ) -> Result<Bundle, Error> {
        Ok(Bundle {
            n,
            b,
            s,
            opt,
            items,
            pair,
        })
    }

    async fn write_slow(&self) -> Result<String, Error> {
        let reply = http::post("http://allowed.test/write")
            .body("payload")
            .send()
            .await?;
        Ok(format!(
            "{}:{}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ))
    }

    async fn crash(&self) -> Result<String, Error> {
        panic!("boom")
    }

    async fn blocked(&self) -> Result<String, Error> {
        let _ = http::get("http://denied.test/secret").send().await?;
        Ok("unreachable".into())
    }
}
"#;
    write_app(&app, &manifest, contract, Some(app_rs), None);

    let out = temp.path().join("out");
    let env = crate::build(&Build {
        app: app.clone(),
        out: out.clone(),
        development: true,
        fragment: None,
    });
    assert_eq!(env.verdict, Verdict::Pass, "{env:?}");

    let assets = out.join("assets");
    let entry = fs::read_dir(&assets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            name.starts_with("app.") && name.ends_with(".mjs")
        })
        .unwrap();
    let wasm = fs::read_dir(&assets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "wasm"))
        .unwrap();

    // Request only the three sources `account` calls (`writeSlow`, `odd`, `crash`), while passing
    // all 6 sources `app.rs` offers so the open-time check compares against what the library offers.
    let module = build_code_module(
        &contract::compile(contract).unwrap(),
        &["writeSlow".into(), "odd".into(), "crash".into()],
        &[
            "makePair".into(),
            "odd".into(),
            "echo".into(),
            "writeSlow".into(),
            "crash".into(),
            "blocked".into(),
        ],
        CompiledCode::Plain(fs::read(&wasm).unwrap()),
        &parse_fetch_grants(&serde_json::from_str(&manifest).unwrap()).unwrap(),
        true,
        "account",
    )
    .unwrap();
    for (path, bytes) in &module.assets {
        fs::write(out.join(path), bytes).unwrap();
    }
    let account = out.join(&module.asset_path);

    let script = format!(
        r#"
import {{ readFileSync }} from 'node:fs';
import {{ pathToFileURL }} from 'node:url';

const wasmBytes = readFileSync({wasm_path});
let writeCount = 0;
let deniedHits = 0;
let releaseWrite = null;
let holdFile = null;
let leave = null;
globalThis.addEventListener = (name, listener) => {{ if (name === 'pagehide') leave = listener; }};
const limit = (promise) => {{
  let timer;
  const late = new Promise((_, reject) => {{ timer = setTimeout(() => reject(new Error('no answer')), 5000); }});
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}};
const said = (promise) => limit(promise).then((value) => 'answer ' + value, (e) => e.code ?? e.message);
const same = (got, want) => {{ if (got !== want) throw new Error('expected ' + want + ', got ' + got); }};
let notifyWrite = null;
const waitWrite = (expected) =>
  writeCount >= expected
    ? Promise.resolve()
    : new Promise((resolve, reject) => {{
        const timer = setTimeout(() => reject(new Error('timed out waiting for write ' + expected)), 5000);
        notifyWrite = () => {{
          if (writeCount >= expected) {{
            clearTimeout(timer);
            notifyWrite = null;
            resolve();
          }}
        }};
      }});

globalThis.fetch = async (input, init = {{}}) => {{
  const url = String(input);
  if (url.endsWith('.wasm')) {{
    await holdFile;
    return new Response(wasmBytes, {{
      status: 200,
      headers: {{ 'Content-Type': 'application/wasm' }},
    }});
  }}
  if (url.startsWith('http://denied.test/')) {{
    deniedHits++;
    return new Response('should never happen', {{ status: 200 }});
  }}
  if (url === 'http://allowed.test/write') {{
    writeCount++;
    if (init.redirect !== 'error') throw new Error('a redirect could leave the grants');
    notifyWrite?.();
    return await new Promise((resolve, reject) => {{
      init.signal?.addEventListener('abort', () => reject(new Error('aborted')));
      releaseWrite = () => resolve(new Response('ok', {{ status: 201 }}));
    }});
  }}
  throw new Error('unexpected fetch: ' + url);
}};

const mod = await import(pathToFileURL({entry_path}).href);

// 1. Round-trip all Plan value types (some + none).
const r1 = await mod.echo(-3.5, true, 'héllo', 'present', [10, 20.5], {{ label: 'k', count: 7 }});
if (JSON.stringify(r1) !== JSON.stringify({{ n: -3.5, b: true, s: 'héllo', opt: 'present', items: [10, 20.5], pair: {{ label: 'k', count: 7 }} }})) {{
  throw new Error('r1 mismatch: ' + JSON.stringify(r1));
}}
const r2 = await mod.echo(0, false, '', null, [], {{ label: '', count: 0 }});
if (JSON.stringify(r2) !== JSON.stringify({{ n: 0, b: false, s: '', opt: null, items: [], pair: {{ label: '', count: 0 }} }})) {{
  throw new Error('r2 mismatch: ' + JSON.stringify(r2));
}}

// 2. Denied origin fails with E_NETWORK without touching network.
let netErr = null;
try {{
  await mod.blocked();
}} catch (e) {{
  netErr = e;
}}
if (!netErr || netErr.code !== 'E_NETWORK' || deniedHits !== 0) {{
  throw new Error('expected E_NETWORK without network hit, got ' + JSON.stringify({{ code: netErr?.code, deniedHits }}));
}}

// 4. Panic between a write and its reply -> E_UNKNOWN, one write, next call works.
const firstWrite = waitWrite(1);
const pending = mod.writeSlow();
await firstWrite;
if (writeCount !== 1) throw new Error('expected 1 write before crash, got ' + writeCount);
const crashPromise = mod.crash().catch((e) => e);
let writeErr = null;
try {{
  await pending;
}} catch (e) {{
  writeErr = e;
}}
await crashPromise;
if (!writeErr || writeErr.code !== 'E_UNKNOWN') {{
  throw new Error('expected E_UNKNOWN after panic, got ' + JSON.stringify({{ code: writeErr?.code, msg: writeErr?.message }}));
}}
if (writeCount !== 1) {{
  throw new Error('expected exactly 1 write, got ' + writeCount);
}}

// 5. Next call after panic reopens the library and works cleanly.
const after = await mod.echo(9, true, 'recovered', null, [1], {{ label: 'ok', count: 1 }});
if (after.s !== 'recovered') throw new Error('recovery call failed: ' + JSON.stringify(after));

// 6. Subsequent write succeeds once server answers.
const secondWrite = waitWrite(2);
const nextWrite = mod.writeSlow();
await secondWrite;
releaseWrite();
const reply = await nextWrite;
if (reply !== '201:ok') throw new Error('expected 201:ok, got ' + reply);

// 7. A field with the name of an accessor is a field.
const odd = await mod.odd();
if (!Object.hasOwn(odd, '__proto__') || odd['__proto__'] !== 'own') throw new Error('lost a field');

// 8. A page that the browser keeps for Back keeps its library. One that it drops does not.
const third = waitWrite(3);
const kept = said(mod.writeSlow());
await third;
leave({{ persisted: true }});
releaseWrite();
same(await kept, 'answer 201:ok');
const fourth = waitWrite(4);
const dropped = said(mod.writeSlow());
await fourth;
leave({{ persisted: false }});
same(await dropped, 'E_UNKNOWN');

// 9. A login that ends takes its requests with it, and its functions reach no later library.
const accounts = await import(pathToFileURL({account_path}).href);
const first = accounts.create();
const fifth = waitWrite(5);
const theirs = said(first.writeSlow());
await fifth;
first['exact:close']();
same(await theirs, 'E_UNKNOWN');
same(await said(first.odd().then(() => 'ran')), 'the session closed');
const second = accounts.create();
if (!Object.hasOwn(await second.odd(), '__proto__')) throw new Error('no library for the next login');

// 10. A call that still waits for the file sends nothing after the page closed.
let fileArrives;
holdFile = new Promise((resolve) => {{ fileArrives = resolve; }});
const late = await import(pathToFileURL({entry_path}).href + '?late');
const waiting = said(late.writeSlow());
late['exact:close']();
fileArrives();
same(await waiting, 'the session closed');
same(writeCount, 5);
console.log('ALL_OK');
"#,
        wasm_path = serde_json::to_string(&wasm.to_string_lossy().as_ref()).unwrap(),
        entry_path = serde_json::to_string(&entry.to_string_lossy().as_ref()).unwrap(),
        account_path = serde_json::to_string(&account.to_string_lossy().as_ref()).unwrap(),
    );
    let output = crate::tests::run_js(&script);
    assert_eq!(String::from_utf8_lossy(&output).trim(), "ALL_OK");
}

#[test]
fn generated_module_sends_headers_reads_reply_headers_and_refuses_forbidden_headers() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    let manifest = json!({
        "app": { "id": "dev.exact.headers", "name": "Headers" },
        "grants": ["net.fetch http://allowed.test"]
    })
    .to_string();
    let contract = r#"type Sent = { status: number, body: string, etag: string, location: string }

component App:
  mutation putItem as shape Sent
  action go:
    send putItem = put("PUT", "Authorization", "Bearer tok", "payload")
  view:
    text "ok"
"#;
    let app_rs = r#"use exact_app::{http, Error};
use exact_types::Sent;

#[derive(Default)]
struct HeadersApp;

exact_app::export!(HeadersApp: put);

impl HeadersApp {
    async fn put(
        &self,
        method: String,
        name: String,
        value: String,
        body: String,
    ) -> Result<Sent, Error> {
        let reply = http::request(&method, "http://allowed.test/item")
            .header(&name, &value)
            .header("X-Tag", "a")
            .header("X-Tag", "b")
            .body(body)
            .send()
            .await?;
        let etag = reply.header("ETAG").unwrap_or("").to_owned();
        let location = reply.header("location").unwrap_or("").to_owned();
        let body = String::from_utf8_lossy(&reply.body).into_owned();
        Ok(Sent {
            status: f64::from(reply.status),
            body,
            etag,
            location,
        })
    }
}
"#;
    write_app(&app, &manifest, contract, Some(app_rs), None);

    let out = temp.path().join("out");
    let env = crate::build(&Build {
        app: app.clone(),
        out: out.clone(),
        development: true,
        fragment: None,
    });
    assert_eq!(env.verdict, Verdict::Pass, "{env:?}");

    let assets = out.join("assets");
    let entry = fs::read_dir(&assets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            name.starts_with("app.") && name.ends_with(".mjs")
        })
        .unwrap();
    let wasm = fs::read_dir(&assets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "wasm"))
        .unwrap();

    let script = format!(
        r#"
import {{ readFileSync }} from 'node:fs';
import {{ pathToFileURL }} from 'node:url';

const wasmBytes = readFileSync({wasm_path});
const seen = [];

globalThis.fetch = async (input, init = {{}}) => {{
  const url = String(input);
  if (url.endsWith('.wasm')) {{
    return new Response(wasmBytes, {{
      status: 200,
      headers: {{ 'Content-Type': 'application/wasm' }},
    }});
  }}
  const h = new Headers(init.headers);
  seen.push({{
    url,
    method: init.method,
    auth: h.get('authorization'),
    xTag: h.get('x-tag'),
    body: init.body ? new TextDecoder().decode(init.body) : '',
  }});
  return new Response('saved', {{
    status: 200,
    headers: {{ ETag: '"rev-3"', Location: '/item/3', 'Content-Type': 'text/plain' }},
  }});
}};

const mod = await import(pathToFileURL({entry_path}).href);

const ok = await mod.put('PUT', 'Authorization', 'Bearer tok', 'payload');
if (JSON.stringify(ok) !== JSON.stringify({{ status: 200, body: 'saved', etag: '"rev-3"', location: '/item/3' }})) {{
  throw new Error('unexpected ok reply: ' + JSON.stringify(ok));
}}
if (seen.length !== 1 || seen[0].method !== 'PUT' || seen[0].auth !== 'Bearer tok' || seen[0].xTag !== 'a, b' || seen[0].body !== 'payload') {{
  throw new Error('unexpected fetch call: ' + JSON.stringify(seen));
}}

const refused = [
  ['PUT', 'Host', 'evil.test', 'Host'],
  ['PUT', 'Content-Length', '7', 'Content-Length'],
  ['PUT', 'Transfer-Encoding', 'chunked', 'Transfer-Encoding'],
  ['PUT', 'Cookie', 'a=1', 'Cookie'],
  ['PUT', 'Origin', 'https://other.test', 'Origin'],
  ['PUT', 'Sec-Fetch-Site', 'same-origin', 'Sec-Fetch-Site'],
  ['PUT', 'Proxy-Authorization', 'Basic x', 'Proxy-Authorization'],
  ['PUT', 'X-HTTP-Method-Override', 'TRACE', 'X-HTTP-Method-Override'],
  ['PUT', 'Bad Name', '1', 'Bad Name'],
  ['PUT', 'X-Line', 'a\r\nb', 'X-Line'],
  ['PUT', 'X-End', 'a\r\n', 'X-End'],
  ['PUT', 'X-Bell', 'a\x07b', 'X-Bell'],
  ['TRACE', 'Authorization', 'Bearer tok', 'TRACE'],
];

for (const [method, name, value, needle] of refused) {{
  let err = null;
  try {{
    await mod.put(method, name, value, 'payload');
  }} catch (e) {{
    err = e;
  }}
  if (!err || err.code !== 'E_NETWORK' || !String(err.message).includes(needle)) {{
    throw new Error('expected E_NETWORK naming ' + needle + ', got ' + JSON.stringify({{ code: err?.code, msg: err?.message }}));
  }}
}}
if (seen.length !== 1) {{
  throw new Error('refused header/method still called fetch: ' + JSON.stringify(seen));
}}
console.log('HEADERS_OK');
"#,
        wasm_path = serde_json::to_string(&wasm.to_string_lossy().as_ref()).unwrap(),
        entry_path = serde_json::to_string(&entry.to_string_lossy().as_ref()).unwrap(),
    );
    let output = crate::tests::run_js(&script);
    assert_eq!(String::from_utf8_lossy(&output).trim(), "HEADERS_OK");
}

#[test]
fn flat_record_list_matches_golden_bytes_and_calls_app_rs_table_view() {
    let layout = exact_slab::RowLayout::new(&[
        ("price", exact_slab::ColKind::F64, false),
        ("active", exact_slab::ColKind::Bool, false),
        ("name", exact_slab::ColKind::Str, false),
    ])
    .unwrap();
    let direct_rt = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("app-library/web/direct.mjs");
    let golden_js = format!(
        "import {{ pathToFileURL }} from 'node:url';\n\
         const {{ encodeIbsl }} = await import(pathToFileURL({}).href);\n\
         const got = encodeIbsl([{{price:12.5,active:true,name:'hi'}},{{price:4.0,active:false,name:'ok'}}],\
         {},{},{},{},[['price',1,0,{}],['active',4,0,{}],['name',5,0,{}]]);\n\
         console.log(Buffer.from(got).toString('hex'));",
        serde_json::to_string(&direct_rt.to_string_lossy().as_ref()).unwrap(),
        layout.schema_id as u32,
        (layout.schema_id >> 32) as u32,
        layout.stride,
        u8::from(layout.has_null_mask),
        layout.cols[0].offset,
        layout.cols[1].offset,
        layout.cols[2].offset,
    );
    let hex = String::from_utf8_lossy(&crate::tests::run_js(&golden_js))
        .trim()
        .to_owned();
    let expected: String = exact_slab::GOLDEN_ORDER_BYTES
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, expected, "web JS $ibsl must match GOLDEN_ORDER_BYTES");

    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("screen-list");
    let contract = r#"type Order = { price: number, quantity: number, active: bool, name: string }
component App:
  state cart: Order[] = [
    Order(price=12.5, quantity=2, active=true, name="coffee"),
    Order(price=4.0, quantity=5, active=true, name="tea"),
    Order(price=30.0, quantity=1, active=false, name="kettle"),
    Order(price=18.0, quantity=3, active=true, name="beans"),
  ]
  resource total = sumScreen(cart, 10) as shape number
  view:
    text `Total: ${total}`
"#;
    let app_rs = r#"use exact_app::{Error, Table};
use exact_types::Order;

#[derive(Default)]
struct Orders;
exact_app::export!(Orders: sumScreen);

impl Orders {
    async fn sum_screen(&self, orders: Table<Order>, min_price: f64) -> Result<f64, Error> {
        Ok(orders.rows(|rows| {
            rows.iter()
                .filter(|r| r.active() && r.price() >= min_price)
                .map(|r| r.price() * r.quantity())
                .sum::<f64>()
        }))
    }
}
"#;
    write_app(&app, SIMPLE_MANIFEST, contract, Some(app_rs), None);
    let out = temp.path().join("out");
    let built = crate::build(&Build {
        app,
        out: out.clone(),
        development: true,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
    let assets = out.join("assets");
    let entry = fs::read_dir(&assets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            let n = p.file_name().unwrap().to_str().unwrap();
            n.starts_with("app.") && n.ends_with(".mjs")
        })
        .unwrap();
    let wasm = fs::read_dir(&assets)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "wasm"))
        .unwrap();
    let call_js = format!(
        r#"
import {{ readFileSync }} from 'node:fs';
import {{ pathToFileURL }} from 'node:url';
const wasmBytes = readFileSync({wasm_path});
globalThis.fetch = async () => new Response(wasmBytes, {{ status: 200, headers: {{ 'Content-Type': 'application/wasm' }} }});
const mod = await import(pathToFileURL({entry_path}).href);
const total = await mod.sumScreen([
  {{ price: 12.5, quantity: 2, active: true, name: 'coffee' }},
  {{ price: 4.0, quantity: 5, active: true, name: 'tea' }},
  {{ price: 30.0, quantity: 1, active: false, name: 'kettle' }},
  {{ price: 18.0, quantity: 3, active: true, name: 'beans' }},
], 10);
console.log(String(total));
"#,
        wasm_path = serde_json::to_string(&wasm.to_string_lossy().as_ref()).unwrap(),
        entry_path = serde_json::to_string(&entry.to_string_lossy().as_ref()).unwrap(),
    );
    let got = crate::tests::run_js(&call_js);
    assert_eq!(String::from_utf8_lossy(&got).trim(), "79");
}

#[path = "app_data_direct_tests.rs"]
mod direct_tests;
#[path = "app_data_code_languages_tests.rs"]
mod languages;
#[path = "app_data_typed_tests.rs"]
mod typed_tests;
