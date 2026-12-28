use super::*;

#[test]
#[ignore = "launches a release with an off-main engine on a Simulator"]
fn worker_checks_update_kinds() {
    if std::env::var("EXACT_APPLE_WORKER").as_deref() == Ok("1") {
        check_update_kinds(false);
    } else {
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "kinds::worker_checks_update_kinds",
                "--ignored",
                "--nocapture",
            ])
            .env("EXACT_APPLE_WORKER", "1")
            .status()
            .unwrap();
        assert!(status.success());
    }
}

#[test]
#[ignore = "launches a standalone canvas release on a Simulator"]
fn canvas_checks_update_kinds() {
    check_update_kinds(true);
}

fn check_update_kinds(canvas: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (name, extra, entry) = if canvas {
        let fixture = exact_apple_tool::root().join("apple/tool/tests/canvas/resident");
        std::os::unix::fs::symlink(fixture.join("data"), dir.path().join("data")).unwrap();
        (
            "canvas-updates",
            r##"canvas surface=rectangle(36, "#d02020") width=100 height=32"##,
            "exact_host_canvas_session",
        )
    } else {
        (
            "worker-updates",
            r#"button "More" appearance="auto" -exact-control-size="regular" press=more"#,
            "exact_worker_create_styled_ctx_inputs",
        )
    };
    let page = |label: &str, field: &str| {
        format!(
            r#"component App:
  state count = 1
  action more:
    count = 2
  view:
    column:
      text (count == 1 ? "{label}" : "Pressed") font-size=20
      {extra}
{field}"#
        )
    };
    let bad = page("Unsupported", "      input aria-label=\"Name\"\n");
    let good = page("Updated", "");
    let installed = page("Embedded", "");
    check_release(
        dir.path(),
        name,
        [&installed, &bad, &good],
        "node.TextInput",
        entry,
        canvas,
    );
}

fn check_release(
    dir: &Path,
    name: &str,
    [installed, bad, good]: [&str; 3],
    kind: &str,
    entry: &str,
    canvas: bool,
) {
    let (mut journey, origin, [bad, good]) =
        install(dir, name, installed, [bad, good], entry, canvas);
    origin.serve(bad.json());
    let first = journey.launch();
    first.screen("Embedded");
    journey.until("sequence 2 staged", 30, |r| sequence(&r["a"]) == Some(2));
    journey.stop(&first);
    origin.serve(good.json());
    let kept = journey.launch();
    let refusal = journey.logged(&kept, "refused the update");
    eprintln!("{refusal}");
    assert!(refusal.contains(kind), "{refusal}");
    kept.screen("Embedded");
    journey.until("sequence 3 staged", 30, |r| sequence(&r["a"]) == Some(3));
    journey.stop(&kept);
    origin.serve(Vec::new());
    let updated = journey.launch();
    updated.screen("Updated");
    journey.stop(&updated);
}

#[test]
#[ignore = "launches a release with a header search field and swipe actions on a Simulator"]
fn a_search_toggle_cannot_report_a_swipe() {
    let dir = tempfile::tempdir().unwrap();
    let installed = include_str!("search.contract");
    let bad = installed
        .replace("delete=go", "delete=go toggle=changed")
        .replace("Embedded", "Unsupported");
    let good = installed.replace("Embedded", "Updated");
    check_release(
        dir.path(),
        "search-updates",
        [installed, &bad, &good],
        "handlers.swipe-toggle",
        "exact_delivery_is_staged",
        false,
    );
}

fn install<const N: usize>(
    dir: &Path,
    name: &str,
    installed: &str,
    updates: [&str; N],
    entry: &str,
    canvas: bool,
) -> (Journey, Origin, [Release; N]) {
    let base = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 120;
    let keys = Keys::new();
    let app = json!({
        "app": {"id": "org.example.updates", "name": "Updates"},
        "host": {"ios": {"updates": {"expressions": "any"}, "minimumOS": "26.0"}},
    });
    fs::write(dir.join("app.json"), app.to_string()).unwrap();
    let source = dir.join("app.contract");
    let mut seq = 1;
    let releases = updates.map(|text| {
        seq += 1;
        fs::write(&source, text).unwrap();
        let plan = contract::compile_path(&source).unwrap().encode();
        keys.release(seq, base + 10 * seq, &plan)
    });
    let origin = Origin::start(releases.iter().map(|r| r.blob.clone()).collect());
    write_bootstrap(
        dir,
        &keys.root(base),
        &format!("http://127.0.0.1:{}/metadata.json", origin.port),
        base,
    );
    fs::write(&source, installed).unwrap();
    let app = build::build_path(OPTIONS, name, &source, !canvas).unwrap();
    assert!(
        !link::live(&link::link_map(&app), entry).is_empty(),
        "missing {entry}"
    );
    let device = Simulator::fresh_named("fx-apple-updates").unwrap();
    device.install(&app).unwrap();
    let journey = Journey {
        device,
        app,
        evidence: dir.to_owned(),
        launches: 0,
    };
    (journey, origin, releases)
}

#[path = "../support/ui.rs"]
mod ui;

#[test]
#[ignore = "swipes a row in a signed update on a Simulator"]
fn an_update_can_add_a_row_toggle_when_another_row_reports_swipes() {
    let dir = tempfile::tempdir().unwrap();
    let source = include_str!("../gestures/swipe-state/app.contract");
    let installed = source.replace("toggle=changed(item)", "");
    let next = source.replace("state log = \"log\"", "state log = \"Updated\"");
    let (mut journey, origin, [update]) = install(
        dir.path(),
        "swipe-updates",
        &installed,
        [&next],
        "exact_delivery_is_staged",
        false,
    );
    origin.serve(update.json());
    let first = journey.launch();
    first.screen("log");
    journey.until("sequence 2 staged", 30, |r| sequence(&r["a"]) == Some(2));
    journey.stop(&first);
    origin.serve(Vec::new());
    let observer = include_str!("../gestures/Drags.swift")
        .replace("PRODUCT_IDENTIFIER", &journey.app.identifier)
        .replace(
            "var expected: [String: [String]] = [:]",
            "XCTAssertEqual(log.label, \"Updated\")\n    var expected: [String: [String]] = [:]",
        );
    ui::run_xctest(&journey.device, "testSwipeState", &observer).unwrap();
}
