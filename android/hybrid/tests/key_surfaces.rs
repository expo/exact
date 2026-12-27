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

/// The host names the lock keys before the modifiers of a chord, and gives a press its pointer
/// after them.
#[cfg(all(exact_event_facts, exact_press_detail))]
#[test]
fn a_key_and_a_press_say_what_they_were_meant_for_and_what_sent_them() {
    let plan = contract::compile(
        r#"component App:
  state log = ""
  action first(key: string, e: KeyboardEvent):
    if key == "ArrowDown":
      preventDefault()
  action last(key: string, e: KeyboardEvent):
    log = `${log}${key} ${e.target}${e.defaultPrevented ? " prevented" : ""}${e.getModifierState("CapsLock") ? " caps" : ""}${e.getModifierState("NumLock") ? " num" : ""}${e.shiftKey ? " shift" : ""};`
  action pressed(e: MouseEvent):
    log = `${log}${e.target}[${e.pointerType}]${e.getModifierState("CapsLock") ? " caps" : ""};`
  view:
    column keydown=last:
      column keydown=first:
        view id="grid" testId="grid" tabindex=0 keydown=last role="group" aria-label="Grid" height=60
      button id="save" testId="save" press=pressed width=200 height=100 box-sizing="border-box" border-width=0 padding=0 appearance="none" aria-label="Save":
        view id="left" testId="left" width=60 height=40
      text log testId="log"
"#,
    )
    .unwrap();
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
    let grid = scene.by_test_id("grid").unwrap();
    let (shown, generation) = (scene.revision, scene.nodes[&grid].generation);
    for key in [
        "CapsLock+Shift+A\nKeyA",
        "CapsLock+NumLock+ArrowDown\nArrowDown",
        "b\nKeyB",
    ] {
        session.key(shown, grid, generation, format!("{key}\nfalse\nfalse"), 1);
    }
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    let save = scene.by_test_id("save").unwrap();
    let kind = exact_scene::NativeEvent::Activate as u32;
    let [x, y, ..] = scene.nodes[&scene.by_test_id("left").unwrap()].frame;
    let inner = format!("90,90,80,1,{},{}", x + 5., y + 5.);
    let edge = "199,99,32,1,199,99".to_owned();
    for value in [inner, edge, String::new()] {
        let (shown, generation) = (scene.revision, scene.nodes[&save].generation);
        assert!(session.native_event(shown, save, generation, kind, value, 1));
        scene.apply(&session.take_and_acknowledge_delta().unwrap());
    }
    assert_eq!(
        scene.nodes[&scene.by_test_id("log").unwrap()].text,
        concat!(
            "A grid caps shift;A grid caps shift;",
            "ArrowDown grid caps num;ArrowDown grid prevented caps num;",
            "b grid;b grid;left[touch] caps;save[pen];save[];"
        )
    );
}

/// Android has no default to prevent for a press, so nothing takes that `preventDefault()` away.
#[cfg(exact_event_facts)]
#[test]
fn a_key_does_not_inherit_the_answer_to_a_press() {
    let plan = contract::compile(
        r#"component App:
  state log = ""
  action pressed:
    preventDefault()
  action heard(key: string, e: KeyboardEvent):
    log = `${log}${key}${e.defaultPrevented ? " prevented" : ""};`
    if key == "a":
      preventDefault()
  view:
    column:
      view id="grid" testId="grid" tabindex=0 keydown=heard role="group" aria-label="Grid" height=60
      button "Save" testId="save" press=pressed
      text log testId="log"
"#,
    )
    .unwrap();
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
    let [grid, save] = ["grid", "save"].map(|id| scene.by_test_id(id).unwrap());
    let shown = scene.revision;
    assert!(session.press(shown, save, scene.nodes[&save].generation, 1));
    for (key, taken) in [("a", true), ("b", false)] {
        let key = format!("{key}\n\nfalse\nfalse");
        assert_eq!(
            session.key(shown, grid, scene.nodes[&grid].generation, key, 1),
            taken
        );
    }
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    let log = scene.by_test_id("log").unwrap();
    assert_eq!(scene.nodes[&log].text, "a;b;");
}
