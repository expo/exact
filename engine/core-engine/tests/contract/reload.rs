use super::{host, VIEWPORT};
use exact_core_engine::CoreEngine;
use exact_plan::Value;

/// A replacement plan opens with the facts of the session before it, so a state that only the new
/// plan has starts with the person's clock.
#[test]
fn a_state_that_a_reload_adds_starts_with_the_facts_of_the_session() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("strings")).unwrap();
    std::fs::write(dir.path().join("strings/en.json"), "{}").unwrap();
    std::fs::write(dir.path().join("strings/de.json"), "{}").unwrap();
    let compiled = |states: &str| {
        let path = dir.path().join("app.contract");
        let source = format!("component App:\n{states}  view:\n    text \"Clock\"\n");
        std::fs::write(&path, source).unwrap();
        contract::compile_path(&path).unwrap()
    };
    let first = compiled("  state count = 1\n");
    let next = compiled("  state count = 0\n  state opened = formatTime(54000000, 0, \"short\")\n");
    let mut engine: CoreEngine = CoreEngine::open_terminal(
        first,
        1,
        host(VIEWPORT).platform,
        VIEWPORT,
        exact_core_link::terminal(),
    )
    .unwrap();
    engine.update_host_facts(|facts| facts.format_locale = "en-US-u-hc-h23".into());
    engine
        .open_terminal_with_surface("/", Default::default())
        .unwrap();
    let (reloaded, ..) = engine
        .reload_terminal_plan(next, 2, &[], Default::default())
        .unwrap();
    assert_eq!(reloaded.slot_by_name("count"), Some(&Value::Number(1.)));
    assert_eq!(reloaded.slot_by_name("opened"), Some(&Value::str("15:00")));
}
