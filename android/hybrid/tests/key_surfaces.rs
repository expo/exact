//! The keys that a focused canvas or box sends to the session.
#![cfg(all(exact_native, exact_key_routes, exact_field_commands))]

mod wire;

use exact_android::{FixedMeasure, Session};
use exact_engine_api::{SafeAreaInsets, DEFAULT_VIEWPORT};

const TERMINAL: &str = r#"component App:
  state log = ""
  state opens = true
  action hear(key: string, e: KeyboardEvent):
    log = `${log}${e.ctrlKey ? "^" : ""}${key}${e.repeat ? "*" : ""} `
    if e.key == "Tab" && !e.shiftKey:
      preventDefault()
    if e.key == "Escape":
      stopPropagation()
  action outer(key: string):
    log = `${log}(${key}) `
  action toggle:
    opens = !opens
    focus("screen")
  view:
    column keydown=outer:
      canvas id="screen" testId="screen" tabindex=0 keydown=hear inputmode=(opens ? "text" : "none") aria-label="Terminal" height=60
      view testId="box" tabindex=0 keydown=outer role="group" aria-label="Box" height=20
      view role="button" testId="card" press=toggle keydown=outer:
        text "Card"
      view role="button" testId="row" tabindex=0 press=toggle keydown=outer:
        text "Row"
      button "Keyboard" testId="toggle" press=toggle
      text log testId="log"
"#;

const TAKES_KEYS: u32 = 1 << 14 | 1 << 2;
const OPENS_KEYBOARD: u32 = 1 << 8;

fn start() -> (Session, wire::Mirror) {
    let plan = contract::compile(TERMINAL).unwrap();
    let mut session = Session::boot(
        &plan.encode(),
        1,
        DEFAULT_VIEWPORT,
        SafeAreaInsets::default(),
        FixedMeasure,
    )
    .unwrap();
    let mut scene = wire::Mirror::default();
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    (session, scene)
}

#[test]
fn keys_keep_their_order_and_answer_whether_the_app_took_them() {
    let (mut session, mut scene) = start();
    let screen = scene.by_test_id("screen").unwrap();
    let (shown, generation) = (scene.revision, scene.nodes[&screen].generation);
    let mut send = |key: &str| session.key(shown, screen, generation, key.into(), 1);
    // The canvas still shows the revision of the first key when a person types the next ones.
    for key in ["l", "s", " ", "Enter"] {
        assert!(!send(&format!("{key}\n\nfalse\nfalse")), "{key}");
    }
    assert!(!send("Control+c\nKeyC\nfalse\nfalse"));
    assert!(!send("Backspace\nBackspace\nfalse\nfalse"));
    assert!(!send("Backspace\nBackspace\ntrue\nfalse"));
    assert!(send("Tab\nTab\nfalse\nfalse"), "the app keeps Tab");
    assert!(!send("Shift+Tab\nTab\nfalse\nfalse"));
    assert!(!send("Escape\nEscape\nfalse\nfalse"));
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    let log = &scene.nodes[&scene.by_test_id("log").unwrap()].text;
    let keys = [
        "l",
        "s",
        " ",
        "Enter",
        "^c",
        "Backspace",
        "Backspace*",
        "Tab",
        "Tab",
    ];
    let around = |key: &&str| format!("{key} ({}) ", key.trim_matches(['^', '*']));
    let heard: String = keys.iter().map(around).collect();
    assert_eq!(*log, format!("{heard}Escape "));
}

#[test]
fn a_key_for_a_mount_that_is_gone_is_not_taken() {
    let (mut session, scene) = start();
    let screen = scene.by_test_id("screen").unwrap();
    let generation = scene.nodes[&screen].generation + 1;
    assert!(!session.key(
        scene.revision,
        screen,
        generation,
        "Tab\nTab\nfalse\nfalse".into(),
        1
    ));
    assert!(session.take_and_acknowledge_delta().is_none());
}

#[test]
fn the_scene_says_which_elements_take_keys_and_which_opens_the_keyboard() {
    let (mut session, mut scene) = start();
    let flags = |scene: &wire::Mirror, name: &str| {
        scene.nodes[&scene.by_test_id(name).unwrap()].flags & (TAKES_KEYS | OPENS_KEYBOARD)
    };
    assert_eq!(flags(&scene, "screen"), TAKES_KEYS | OPENS_KEYBOARD);
    assert_eq!(flags(&scene, "box"), TAKES_KEYS);
    assert_eq!(flags(&scene, "row"), TAKES_KEYS);
    for no_tabindex in ["card", "toggle"] {
        assert_ne!(flags(&scene, no_tabindex) & TAKES_KEYS, TAKES_KEYS);
    }
    let toggle = scene.by_test_id("toggle").unwrap();
    let generation = scene.nodes[&toggle].generation;
    assert!(session.press(scene.revision, toggle, generation, 1));
    let delta = session.take_and_acknowledge_delta().unwrap();
    let screen = scene.by_test_id("screen").unwrap();
    let focus: Vec<u8> = [0x4558_5256, 1, screen, 3]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    assert!(delta.windows(focus.len()).any(|part| part == focus));
    scene.apply(&delta);
    assert_eq!(flags(&scene, "screen"), TAKES_KEYS);
}
