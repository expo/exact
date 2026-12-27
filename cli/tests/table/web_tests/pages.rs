//! What a browser test shows of the published page, and what it says of a wrong one.
use super::run;

const MANIFEST: &[u8] = br#"{"app":{"id":"example.test","name":"Test"}}"#;

/// Fills the canvas with one opaque red rectangle.
const RED: &str = r#"(module
  (@custom "exact.drawer.layout" "{\22version\22:3,\22args\22:[{\22Scalar\22:\22Number\22}]}")
  (memory (export "memory") 1 1)
  (global (export "__heap_base") i32 (i32.const 1024))
  (func (export "draw_layout") (result i32) i32.const 583116882)
  (func (export "draw_run") (param i32 i32 i32) (result i32)
    (f64.store offset=16 (local.get 2) (f64.const 1000))
    (f64.store offset=24 (local.get 2) (f64.const 1000))
    (i32.store offset=32 (local.get 2) (i32.const 0xff0000ff))
    (i32.store offset=36 (local.get 2) (i32.const 1))
    i32.const 1))"#;

#[test]
#[ignore = "reads the pixels of a real browser"]
fn a_drawing_fills_its_canvas() {
    let app = br##"component App:
  state x = 10
  action more:
    x = x + 1
  view:
    column:
      canvas surface=paint(x) width=40 height=40 testId="art"
      view width=40 height=40 background-color="#ff0000" testId="red"
      view width=40 height=40 background-color="#0000ff" testId="blue"
      button "More" press=more testId="more"
"##;
    let suite = br#"test "at once" on web:
  remember screenshot "red" at 10 10 size 20 20 as red
  expect screenshot "art" at 10 10 size 20 20 matches red within 0
test "after a change" on web:
  tap "more"
  remember screenshot "red" at 10 10 size 20 20 as red
  expect screenshot "art" at 10 10 size 20 20 matches red within 0
test "another colour" on web:
  remember screenshot "blue" at 10 10 size 20 20 as blue
  expect screenshot "art" at 10 10 size 20 20 matches blue within 0
"#;
    let drawer = wat::parse_str(RED).unwrap();
    let files: super::super::Files = &[
        (
            "app.json",
            br#"{"app":{"id":"example.test","name":"Test"},"web_drawers":{"paint":{"wasm":"drawers/paint.wasm","memory_pages":1}}}"#,
        ),
        ("app.contract", app),
        ("app.test.contract", suite),
        ("drawers/paint.wasm", &drawer),
    ];
    let (out, _) = run("exact test web", files);
    let [wrong] = &out.findings[..] else {
        panic!("{:?}", out.findings)
    };
    assert_eq!(wrong.range.as_ref().unwrap().line, 10, "{wrong:?}");
}

/// Each app has one feature that the web once refused.
#[test]
#[ignore = "launches a browser"]
fn an_app_that_the_web_publishes_reaches_its_first_step() {
    for view in [
        r#"text "10" testId="x" -exact-layout-transition="200ms ease""#,
        r#"scroll height=100 refresh=more:
        text "10" testId="x""#,
        r#"button "10" press=more testId="x""#,
    ] {
        let app = format!(
            "component App:\n  action more:\n    scrollBy(0, 100)\n  view:\n    column:\n      {view}\n"
        );
        let files: super::super::Files = &[
            ("app.json", MANIFEST),
            ("app.contract", app.as_bytes()),
            (
                "app.test.contract",
                b"test \"opens\":\n  expect text \"x\" == \"10\"\n",
            ),
        ];
        for command in ["exact check web", "exact test web"] {
            let (out, _) = run(command, files);
            assert_eq!(out.exit_code, 0, "{command}: {view}: {:?}", out.findings);
        }
    }
}

#[test]
#[ignore = "compares a browser publication with the hostless driver"]
fn every_wrong_check_is_reported_as_without_a_browser() {
    let app = br#"component App:
  state x = 10
  action more:
    x = x + 1
  view:
    column:
      text x testId="x"
      button "More" press=more testId="more"
"#;
    let suite = r#"test "wrong":
  expect text "x" == "11" // wrong
  expect tree missing "x" // wrong
  expect tree has "mor" // wrong
  expect text "x" == "10"
  tap "more"
  expect text "mor" == "12" // wrong
  expect state x == 13 // wrong
  expect enabled "mor" // wrong
  expect name "more" == "Less" // wrong
  expect fetch "/a" times == 1 // wrong
  expect request GET "/a" // wrong
  expect text "x" == "11"
"#;
    let files: super::super::Files = &[
        ("app.json", MANIFEST),
        ("app.contract", app),
        ("app.test.contract", suite.as_bytes()),
    ];
    let [hostless, browser] = ["exact test", "exact test web"].map(|command| {
        let (out, _) = run(command, files);
        let lines: Vec<_> = (out.findings.iter())
            .map(|f| (f.id.as_str(), f.range.as_ref().unwrap().line))
            .collect();
        assert_eq!(lines, super::wrong_lines(suite), "{command}");
        out.result["tests"][0]["failures"].clone()
    });
    assert_eq!(hostless, browser);
    assert_eq!(browser[2], r#"expected tree to have "mor""#);
    assert_eq!(
        browser[3],
        r#"expected text "mor" to be "12", but no node has testId "mor" (did you mean "more"?)"#
    );
}
