use super::{first_message, write_app, SIMPLE_APP_RS, SIMPLE_MANIFEST};
use crate::Build;
use exact_op::Verdict;
use serde_json::json;
use std::fs;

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

    // 9. Pure app.rs stays live (not folded) when background_tasks, live_activities press,
    //    or delivery.json is declared so the compiled library links at runtime.
    let bg_app = temp.path().join("bg-live");
    write_app(
        &bg_app,
        r#"{"app":{"id":"dev.exact.bg","name":"Bg"},"background_tasks":[{"id":"refresh","kind":"refresh","handler":"greeting"}]}"#,
        closed_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    assert!(
        crate::rust_snapshot::fold_app_code(&bg_app, &compiled)
            .unwrap()
            .is_none(),
        "background_tasks must keep compiled app code live instead of folding it away"
    );

    let deliv_app = temp.path().join("delivery-live");
    write_app(
        &deliv_app,
        SIMPLE_MANIFEST,
        closed_contract,
        Some(SIMPLE_APP_RS),
        None,
    );
    fs::write(deliv_app.join("delivery.json"), "{}").unwrap();
    assert!(
        crate::rust_snapshot::fold_app_code(&deliv_app, &compiled)
            .unwrap()
            .is_none(),
        "delivery.json must keep compiled app code live so its digest is linked"
    );
}
