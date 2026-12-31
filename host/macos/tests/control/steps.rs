//! What a script sends reaches the app as a person's keys and scrolls do.
use super::*;

const PAGE: &str = r#"component Steps:
  state draft = ""
  state heard = ""
  state moves = ""
  action typed(value: string):
    draft = value
  action key(name: string):
    heard = heard + name + " "
  action leave(name: string):
    if name == "x":
      focus("next")
  action across(x: number, y: number):
    moves = moves + "x"
  action down(x: number, y: number):
    moves = moves + "y"
  action rest(name: string):
    moves = moves + name
  view:
    column width="100%" height="100%":
      text `draft=${draft}`
      text `heard=${heard}`
      text `moves=${moves}`
      input value=draft input=typed keydown=key aria-label="Name" testId="name"
      input keydown=leave aria-label="Code" testId="code"
      input id="next" aria-label="Next" testId="next"
      scroll testId="rail" scroll=across scrollend=rest("X") width=200 height=40 overflow-x="scroll" overflow-y="hidden":
        view width=2000 height=40
      scroll testId="page" scroll=down scrollend=rest("Y") width=200 height=100:
        view width=200 height=2000
"#;

fn build(app: &Path) -> PathBuf {
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"name":"Steps","id":"org.example.steps"}}"#,
    )
    .unwrap();
    std::fs::write(app.join("app.contract"), PAGE).unwrap();
    let cache = workspace_root().join("target/macos-control");
    exact_macos::build::build_or_stamp_dev_host(app, &cache)
        .unwrap()
        .executable
}

#[test]
#[ignore = "runs a script in a hidden development window"]
fn a_character_types_into_the_field_that_has_the_focus() {
    let app = tempfile::tempdir().unwrap();
    let report = app.path().join("report.json");
    // The key that moves the focus goes to neither field.
    let script = "focus:name;key:7:26;key:.;key:\u{1b}:53;focus:code;key:x:7;key:\u{1b}:53;\
                  scroll:rail:20;scroll:rail:40;scroll-settle:rail";
    let ran = crate::run_with_probe_and_script(&build(app.path()), &report, Some(script));
    let texts = ran["texts"].as_array().unwrap();
    let shown = ["draft=7.", "heard=7 . Escape ", "moves=xxX"];
    assert_eq!(texts[..3], shown, "{ran}");
    assert_eq!(ran["focused_test_id"], "next", "{ran}");
    assert_eq!(ran["script"]["missed"], json!(["key:\u{1b}:53"]), "{ran}");
}
