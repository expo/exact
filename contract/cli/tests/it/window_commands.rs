//! The commands an app gives its own window. LLP 1069.010: a quit the app
//! holds leaves full screen and fades its window first. LLP 1133.025 D4: a
//! utility that keeps running puts its window away.

use crate::exact_runner::Kernel;
use crate::exact_runner::{DataError, DataSource, Runner};
use exact_plan::Value;

struct NoData;
impl DataSource for NoData {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
}

fn boot(src: &str) -> Runner<NoData> {
    let plan = contract::compile(src).unwrap_or_else(|e| panic!("{e}"));
    Runner::boot(
        plan,
        NoData,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap()
}

/// `exitFullscreen()` and `setWindowOpacity(opacity)` reach the host in
/// order; a literal opacity outside 0–1 and any argument to
/// `exitFullscreen` are refused.
#[test]
fn a_held_quit_s_window_commands() {
    let src = "component App\n  action conceal(n: number)\n    exitFullscreen()\n    setWindowOpacity(0)\n    setWindowOpacity(n)\n    setWindowAlwaysOnTop(true)\n    setWindowIgnoreMouseEvents(false)\n    setWindowOpacity(n, 200)\n  view\n    button press=conceal(1)\n      text \"Quit\"\n";
    let mut r = boot(src);
    r.act("conceal", vec![Value::Number(0.5)]).unwrap();
    let commands = r.take_commands();
    let named: Vec<(&str, Vec<Value>)> = commands
        .iter()
        .map(|c| (c.name.as_str(), c.args.clone()))
        .collect();
    assert_eq!(
        named,
        [
            ("exitFullscreen", vec![]),
            ("setWindowOpacity", vec![Value::Number(0.0)]),
            ("setWindowOpacity", vec![Value::Number(0.5)]),
            ("setWindowAlwaysOnTop", vec![Value::Bool(true)]),
            ("setWindowIgnoreMouseEvents", vec![Value::Bool(false)]),
            (
                "setWindowOpacity",
                vec![Value::Number(0.5), Value::Number(200.0)]
            ),
        ]
    );
    for (bad, id) in [
        ("exitFullscreen(1)", "type-exit-fullscreen"),
        ("setWindowOpacity(1.5)", "type-window-opacity"),
        ("setWindowOpacity(-1)", "type-window-opacity"),
        ("setWindowOpacity(\"0\")", "type-window-opacity"),
        ("setWindowAlwaysOnTop(1)", "type-argument"),
        ("setWindowIgnoreMouseEvents()", "type-argument"),
        ("setWindowIgnoreMouseEvents(false, true)", "type-argument"),
        ("setWindowOpacity(0, -1)", "type-window-opacity"),
        ("setWindowOpacity(0, true)", "type-window-opacity"),
        ("setWindowOpacity(0, 1, 2)", "type-window-opacity"),
        ("setWindowOpacity()", "type-window-opacity"),
    ] {
        let error = contract::compile(&src.replace("exitFullscreen()", bad)).unwrap_err();
        assert!(format!("{error:?}").contains(id), "{bad}: {error:?}");
    }
}

/// LLP 1133.025 D4: `hideWindow()` reaches the host, beside the window's
/// bare `focus()` that shows it again; an argument is refused.
#[test]
fn a_utility_hides_its_window_and_shows_it_again() {
    let src = "component App\n  action done\n    hideWindow()\n  action show\n    focus()\n  view\n    button press=done\n      text \"Done\"\n";
    let mut r = boot(src);
    r.act("done", vec![]).unwrap();
    r.act("show", vec![]).unwrap();
    let commands = r.take_commands();
    let named: Vec<(&str, usize)> = commands
        .iter()
        .map(|c| (c.name.as_str(), c.args.len()))
        .collect();
    assert_eq!(named, [("hideWindow", 0), ("focus", 0)]);
    let error = contract::compile(&src.replace("hideWindow()", "hideWindow(1)")).unwrap_err();
    assert!(
        format!("{error:?}").contains("type-hide-window"),
        "{error:?}"
    );
}

#[test]
fn only_macos_controls_the_issuing_window() {
    for (name, args) in [
        ("setWindowAlwaysOnTop", "true"),
        ("setWindowIgnoreMouseEvents", "false"),
        ("setWindowOpacity", "0.5, 200"),
    ] {
        let source = format!("component App:\n  action run:\n    {name}({args})\n  view:\n    button \"Run\" press=run\n");
        super::speak_as::check_hosts_of(
            (&["macos"], "macOS entry"),
            &source,
            3,
            &format!("Remove `{name}`"),
        );
    }
}

#[test]
fn a_macos_guard_keeps_window_commands_portable() {
    let source = r#"type Page = { platform: string }
component App:
  resource page = exactPage() as shape Page
  action run:
    if page.platform == "macos":
      setWindowOpacity(0.5)
      setWindowAlwaysOnTop(true)
      setWindowIgnoreMouseEvents(false)
  view:
    button "Run" press=run
"#;
    super::speak_as::check_hosts_of((contract::MODULE_TARGETS, ""), source, 6, "");
}
