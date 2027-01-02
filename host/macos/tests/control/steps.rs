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

/// The pager takes only End, and only while it has the focus.
const PAGER_PAGE: &str = r#"component Pager:
  state page = 1
  action turned(value: string):
    page = page + 1
  action save():
    showModal("failed")
  view:
    column:
      text `page=${page}`
      sample-pager phase="" message=turned testId="pager" width=50 height=50
      button "Save" press=save testId="save"
      dialog id="failed" aria-label="Not saved":
        text "Could not save"
"#;

const PAGER: &str = r#"import AppKit
let exactModule: ExactModule.Type = PagerModule.self
final class PagerModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    ["sample-pager": ExactNativeFactory(for: PagerModule.self) { _, _, events in Pager(events: events) }]
  }
}
final class Paper: NSView {
  var turn = {}
  override var acceptsFirstResponder: Bool { true }
  override func keyDown(with event: NSEvent) {
    event.keyCode == 119 ? turn() : super.keyDown(with: event)
  }
}
final class Pager: ExactNativeInstance {
  let paper = Paper()
  override var view: ExactNativeView { paper }
  override var keyView: NSView? { paper }
  override init(events: ExactNativeEvents) {
    super.init(events: events)
    paper.turn = { events.message("next") }
  }
}
"#;

fn build(app: &Path) -> PathBuf {
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"name":"Steps","id":"org.example.steps"}}"#,
    )
    .unwrap();
    std::fs::write(app.join("app.contract"), PAGE).unwrap();
    executable(app)
}

fn executable(app: &Path) -> PathBuf {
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

#[test]
#[ignore = "runs scripts over a native view and a dialog in a hidden development window"]
fn a_key_reaches_the_native_view_with_the_focus_and_a_closed_dialog_has_no_texts() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    std::fs::create_dir_all(app.join("modules/apple")).unwrap();
    std::fs::write(app.join("modules/apple/Pager.swift"), PAGER).unwrap();
    std::fs::write(app.join("app.contract"), PAGER_PAGE).unwrap();
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"name":"Pager","id":"org.example.pager"},"modules":["sample-pager"]}"#,
    )
    .unwrap();
    let pager = executable(app);
    let run = |script| crate::run_with_probe_and_script(&pager, &app.join("report"), Some(script));

    let ran = run("key:x:119;tab;key:x:119;key:x:119;key:x:7");
    assert_eq!(ran["texts"], json!(["page=3", "Save"]), "{ran}");
    assert_eq!(ran["script"]["missed"], json!(["key:x:119", "key:x:7"]));
    let reason = ran["script"]["reasons"][0]["reason"].as_str().unwrap();
    assert!(reason.starts_with("Nothing took this key"), "{ran}");

    let opened = run("press:save;wait:300");
    let texts = opened["texts"].as_array().unwrap();
    assert!(texts.contains(&json!("Could not save")), "{opened}");
    let window = Control::start(&pager, &[]);
    let shown = window.send(r#"{"op":"show"}"#);
    assert_eq!(shown["texts"], json!(["page=1", "Save"]), "{shown}");
    window.close();
}

#[test]
#[ignore = "drives a hidden development window through its control socket"]
fn a_series_of_scrolls_ends_once() {
    let app = tempfile::tempdir().unwrap();
    let window = Control::start(&build(app.path()), &[]);
    let moves = |request: Value| {
        let reply = window.send(&request.to_string());
        assert_eq!(reply["ok"], true, "{request} {reply}");
        reply["texts"][2].as_str().unwrap().to_owned()
    };
    let mut seen = String::from("moves=");
    for (name, step, end) in [("rail", "x", "X"), ("page", "y", "Y")] {
        let scroll = |by: u32| json!({"op": "scroll", "testId": name, "deltaY": by});
        for _ in 0..3 {
            let mut part = scroll(20);
            part["settle"] = json!(false);
            seen += step;
            assert_eq!(moves(part), seen);
        }
        seen += end;
        assert_eq!(moves(scroll(0)), seen);
        // Without `settle`, each command is a movement of its own.
        seen = seen + step + end;
        assert_eq!(moves(scroll(20)), seen);
    }
    let refused = json!({"op": "scroll", "testId": "rail", "settle": 0.5});
    let reason = json!({"ok": false, "error": "settle must be true or false"});
    assert_eq!(window.send(&refused.to_string()), reason);
    window.close();
}

const PAGES: &str = r#"routes nav:
  home "/":
    story "/story"
component Pages:
  state heard = ""
  state note = ""
  action open:
    nav = push(nav, "/story")
  action hear(name: string):
    heard = heard + name + " "
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` position="absolute" inset=0:
          text `heard=${heard}`
          if e.name == "home":
            button "Story" press=open focus=hear("on") blur=hear("off") testId="story"
            input bind=note focus=hear("focus") blur=hear("blur") aria-label="Note" testId="note"
          else:
            button "Listen" press=hear("") testId="listen"
"#;

#[test]
#[ignore = "runs scripts over two pages in a hidden development window"]
fn back_returns_the_keyboard_focus_to_the_control_that_had_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.contract"), PAGES).unwrap();
    std::fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"name":"Pages","id":"org.example.pages"}}"#,
    )
    .unwrap();
    let pages = executable(dir.path());
    let report = dir.path().join("report.json");
    let run = |script| crate::run_with_probe_and_script(&pages, &report, Some(script));

    let back = run("focus:story;press:story;wait-for:listen:5000;focus:listen;back;wait:300");
    assert_eq!(back["script"]["missed"], json!([]), "{back}");
    assert_eq!(back["focused_test_id"], "story", "{back}");
    // A covered button keeps its visit. A field hears `focus` on each return.
    assert_eq!(back["texts"][0], "heard=on ", "{back}");
    let field = run("focus:note;press:story;wait-for:listen:5000;back;wait:300");
    assert_eq!(field["focused_test_id"], "note", "{field}");
    assert_eq!(field["texts"][0], "heard=focus focus ", "{field}");
}

const FILES: &str = r#"component Files:
  state name = ""
  state size = 0
  action picked(files: Picked[]):
    name = files.at(0)?.name ?? ""
    size = files.at(0)?.size ?? 0
  view:
    column:
      input type="file" change=picked display="none" aria-label="Sound" testId="sound"
      if name != "":
        text `${name} ${size}` testId="picked"
"#;

#[test]
#[ignore = "runs a script over a file input in a hidden development window"]
fn a_script_gives_a_file_to_a_file_input() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    std::fs::write(app.join("app.contract"), FILES).unwrap();
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"name":"Files","id":"org.example.files"}}"#,
    )
    .unwrap();
    std::fs::write(app.join("tone.wav"), b"RIFF").unwrap();
    let absent = format!("select:sound:{}", app.join("absent.wav").display());
    let tone = format!("select:sound:{}", app.join("tone.wav").display());
    let ran = crate::run_with_probe_and_script(
        &executable(app),
        &app.join("report.json"),
        Some(&format!("{absent};{tone};wait-for:picked:5000")),
    );
    assert_eq!(ran["script"]["missed"], json!([absent]), "{ran}");
    assert_eq!(ran["texts"], json!(["tone.wav 4"]), "{ran}");
}
