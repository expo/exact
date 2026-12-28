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
        &installed,
        &bad,
        &good,
        "node.TextInput",
        entry,
        canvas,
    );
}

fn check_release(
    dir: &Path,
    name: &str,
    installed: &str,
    bad: &str,
    good: &str,
    kind: &str,
    entry: &str,
    canvas: bool,
) {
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
    let signed = |seq, text| {
        fs::write(&source, text).unwrap();
        let plan = contract::compile_path(&source).unwrap().encode();
        keys.release(seq, base + 10 * seq, &plan)
    };
    let bad = signed(2, bad);
    let good = signed(3, good);
    let origin = Origin::start(BTreeMap::from([bad.blob.clone(), good.blob.clone()]));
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
    let mut journey = Journey {
        device,
        app,
        evidence: dir.to_owned(),
        launches: 0,
    };
    origin.serve(bad.json());
    let first = journey.launch();
    first.screen("Embedded");
    journey.until("sequence 2 staged", 30, |r| sequence(&r["a"]) == Some(2));
    journey.stop(&first);
    origin.serve(good.json());
    let kept = journey.launch();
    eprintln!("Presented {:?}", kept.texts());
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
