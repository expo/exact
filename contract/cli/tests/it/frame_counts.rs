//! `exactFrames()`, the counts of the window's updates (LLP 1079.000).
use std::path::Path;

const APP: &str = r#"type Frames = { updates: number, late: number }
component App:
  resource frames = exactFrames() as shape Frames
  view:
    text `${frames.late} of ${frames.updates}`
"#;

fn check(source: &str, host: &str) -> Result<(), Vec<contract::CompileError>> {
    let path = Path::new("app.contract");
    let mut session = contract::CompileSession::new();
    session.set_contract_overlay(path, source);
    let checked = session.check_target(path, Some(host), &mut Default::default());
    checked.map(drop)
}

#[test]
fn every_app_host_admits_a_frame_reader() {
    let saved = contract::compile(APP).unwrap();
    for host in ["android", "ios", "macos", "web", "linux", "windows"] {
        check(APP, host).unwrap();
        contract::check_plan_target(&saved, host, None, Path::new("app.contract")).unwrap();
    }
}

#[test]
fn the_shape_has_the_two_counts() {
    let late = APP
        .replace("updates: number, ", "")
        .replace(" of ${frames.updates}", "");
    check(&late, "android").unwrap();
    for (from, to) in [
        ("late: number", "late: string"),
        ("late: number", "late: number, dropped: number"),
        ("exactFrames()", "exactFrames(1)"),
    ] {
        let errors = check(&APP.replace(from, to), "android").unwrap_err();
        let said = &errors[0].message;
        assert!(said.contains("{ updates: number, late: number }"), "{said}");
    }
}

#[test]
fn a_frame_shape_must_read_at_least_one_count() {
    let empty = APP
        .replace("updates: number, late: number", "")
        .replace("${frames.late} of ${frames.updates}", "empty");
    assert_eq!(check(&empty, "android").unwrap_err()[0].id, "frame-counts");
}
