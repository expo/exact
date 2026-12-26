//! An app runs without a host whatever it uses that only a host shows or performs.
use super::*;

const COLD: &str = "test \"starts\":\n  expect text \"out\" == \"cold\"\n";

/// An app with these lines in its view, and with these top-level and component declarations.
fn app([top, declarations, view]: [&str; 3]) -> String {
    let lines = view.lines().map(|line| format!("      {line}\n"));
    format!(
        "{top}component App:\n  state hot = false\n  state value = \"\"\n  action flip:\n    hot = !hot\n{declarations}  view:\n    column:\n{}      text (hot ? \"hot\" : \"cold\") testId=\"out\"\n",
        String::from_iter(lines)
    )
}

fn passes(source: &str, tests: &str) {
    let outcome = run_fixture(source, tests);
    let count = tests.matches("test \"").count();
    let all = format!("{count} tests, 0 failed");
    assert_eq!(outcome.text, all, "{source}\n{:#}", outcome.result["tests"]);
}

fn pressed(body: &str) -> [String; 2] {
    let declarations = format!("  action act:\n    {body}\n    hot = true\n");
    let view = "button \"Act\" press=act testId=\"act\"\ninput id=\"file\" type=\"file\" aria-label=\"File\"\ntextarea id=\"field\" value=\"abc\" aria-label=\"Field\"";
    [declarations, view.into()]
}

const FILTER: &str = r##"svg width=9 height=9:
  defs:
    filter id="s" x="-60%" y="-60%" color-interpolation-filters="sRGB":
      feFlood flood-color="#ff0000" flood-opacity=0.5
  path d="M0 0h9v9z" filter="url(#s)""##;

/// Declarations and view lines that an app writes and only a host answers.
const SHOWN: [[&str; 3]; 15] = [
    ["", "", "column visibility=(hot ? \"hidden\" : \"visible\"):\n  text \"x\""],
    ["", "", "textarea value=\"\" aria-label=\"Note\" field-sizing=\"content\""],
    ["", "", FILTER],
    ["", "", "column popover=\"auto\" toggle=flip:\n  text \"x\""],
    ["", "", "input value=value aria-label=\"Name\" beforeinput=flip"],
    ["", "", "audio \"https://a.test/a.mp3\" playing=flip"],
    ["", "", "audio \"https://a.test/b.mp3\" waiting=flip"],
    ["", "", "column drop=flip:\n  text \"x\""],
    ["", "", "column position=\"absolute\" top=\"50%\":\n  text \"x\""],
    ["", "", "column flex=1:\n  column height=\"50%\":\n    text \"x\""],
    ["", "  state n = 3\n  derive wide = `${n * 10}px`\n", "if !hot:\n  column width=wide display=\"grid\" grid-template-columns=`${wide} 1fr`:\n    text \"x\""],
    ["atom rank link=\"rank:\"\n", "  derive faces = [AtomFace(source=\"[1](rank:key)\", label=\"1\", icon=\"\", title=\"\", color=\"\", backgroundColor=\"\", direction=\"\", ariaLabel=\"\")]\n", "text \"Food [1](rank:key)\" markup=\"markdown\" atoms=\"rank\" atomFaces=faces"],
    ["", "  derive ids = [\"a\", \"b\"]\n", "list virtualized=true height=200 estimated-item-height=20 keep-mounted=[\"a\"]:\n  for id in ids key=id:\n    text id"],
    ["style Calm:\n  opacity=1\n  when env.reducedMotion:\n    opacity=0.5\n\n", "", "column style=Calm:\n  text \"x\""],
    ["", "", "column position=\"absolute\" position-try-fallbacks=\"flip-block\" id=\"p\" popover=\"auto\" position-area=\"bottom\":\n  text \"x\""],
];

/// Commands that ask a host for something.
const ASKED: [&str; 4] = [
    "showPicker(\"file\")",
    "saveFile(\"n\", text=\"t\", suggestedName=\"a.md\")",
    "startTrace_EXPERIMENTAL()\n    stopTrace_EXPERIMENTAL()",
    "let at = rangeFrame(\"field\", 0, 1)",
];

#[test]
fn an_app_starts_with_each_construct_that_only_a_host_answers() {
    for parts in SHOWN {
        passes(&app(parts), COLD);
    }
    for body in ASKED {
        let [declarations, view] = pressed(body);
        let tests = "test \"runs the action\":\n  tap \"act\"\n  expect text \"out\" == \"hot\"\n";
        passes(&app(["", &declarations, &view]), tests);
    }
}

#[test]
fn an_app_starts_with_all_of_them_together() {
    let mut whole = [String::new(), String::new(), String::new()];
    for part in SHOWN {
        for (all, one) in whole.iter_mut().zip(part) {
            all.push_str(one);
        }
        whole[2].push('\n');
    }
    let [declarations, view] = pressed(&ASKED.join("\n    "));
    whole[1] += &declarations;
    whole[2] += &view;
    let tests = "test \"runs the action\":\n  tap \"act\"\n  expect text \"out\" == \"hot\"\n";
    passes(&app([&whole[0], &whole[1], &whole[2]]), tests);
}

#[test]
fn a_mode_of_the_design_is_asked_for_and_left_to_the_host() {
    let dir = Dir::fresh().unwrap();
    let [declarations, view] = pressed("setMode(\"density\", \"compact\")");
    let files = [
        ("app.forma", "forma app\n\naxes\n  density = default | compact\n\ntheme\n  surface.page = #ffffff\n    when density = compact: #eeeeee\n".to_owned()),
        ("app.contract", app(["", &declarations, &view])),
        ("app.test.contract", "test \"runs the action\":\n  tap \"act\"\n  expect text \"out\" == \"hot\"\n".to_owned()),
    ];
    for (name, text) in files {
        std::fs::write(dir.0.join(name), text).unwrap();
    }
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(outcome.text, "1 tests, 0 failed", "{:?}", outcome.findings);
}

/// `visibility` inherits, and a visible child of a hidden parent shows.
#[test]
fn a_hidden_control_takes_no_press_or_focus_and_gives_no_name() {
    let view = r#"column visibility=(hot ? "visible" : "hidden"):
  button "Save" press=flip testId="save"
  input value=value aria-label="Name" focus=flip testId="name"
  column visibility="visible":
    button "Help" press=flip testId="help"
button testId="mixed" press=flip:
  text "Send"
  text "now" visibility=(hot ? "visible" : "hidden")"#;
    let source = app(["", "", view]);
    let shown = r#"test "a visible child shows":
  tap "Help"
  expect text "out" == "hot"
  tap "Save"
  expect text "out" == "cold"

test "a hidden part is not in the name":
  expect name "mixed" == "Send"
  tap "help"
  expect name "mixed" == "Send now"
"#;
    passes(&source, shown);
    for (step, said) in [
        ("tap \"Save\"", "Save"),
        ("tap \"save\"", "refused"),
        ("tap \"name\"", "refused"),
        ("type \"name\" \"Ada\"", "refused"),
        ("expect name \"save\" == \"Save\"", "save"),
    ] {
        let tests = format!("test \"refuses\":\n  {step}\n");
        let outcome = run_fixture(&source, &tests);
        let rows = failures(&outcome);
        assert!(
            outcome.text == "1 tests, 1 failed" && format!("{rows:?}").contains(said),
            "{step}: {} {rows:?}",
            outcome.text
        );
    }
}

#[test]
fn a_handler_that_stops_an_event_keeps_it_from_the_elements_around_it() {
    let source = r#"component App:
  state log = ""
  action outer(e: FocusEvent):
    log = `${log}outer:${e.target};`
  action inner(e: FocusEvent):
    stopPropagation()
    log = `${log}inner:${e.target};`
  action key(name: string, e: KeyboardEvent):
    log = `${log}outer:${name};`
  action stop(name: string, e: KeyboardEvent):
    stopPropagation()
    log = `${log}inner:${name};`
  view:
    column focusin=outer keydown=key:
      input id="free" value="" aria-label="Free" testId="free"
      column focusin=inner keydown=stop:
        input id="held" value="" aria-label="Held" testId="held"
      text log testId="log"
"#;
    let tests = r#"test "an event reaches the outer element":
  tap "free"
  type "free" key "a"
  expect text "log" == "outer:free;outer:a;"

test "a stopped event does not":
  tap "held"
  type "held" key "a"
  expect text "log" == "inner:held;inner:a;"
"#;
    passes(source, tests);
}

/// The event names both states. Opening an open popover sends none.
#[test]
fn a_popover_sends_toggle_when_the_test_opens_and_closes_it() {
    let source = r#"component App:
  state log = ""
  action menu(e: ToggleEvent):
    log = `${log}menu:${e.oldState}-${e.newState};`
  action panel(e: ToggleEvent):
    log = `${log}panel:${e.oldState}-${e.newState};`
  action open:
    showPopover("panel")
  action shut:
    hidePopover("panel")
  view:
    column:
      button "Menu" popovertarget="menu" testId="menu-button"
      column id="menu" role="menu" popover="auto" toggle=menu:
        button "Pick" press=shut
      button "Panel" popovertarget="panel" testId="panel-button"
      button "Close" popovertarget="panel" popovertargetaction="hide" testId="close"
      button "Open" press=open testId="open"
      button "Shut" press=shut testId="shut"
      column id="panel" popover="auto" toggle=panel:
        text "x"
      text log testId="log"
"#;
    let tests = r#"test "a button switches its menu":
  tap "menu-button"
  expect text "log" == "menu:closed-open;"
  tap "menu-button"
  expect text "log" == "menu:closed-open;menu:open-closed;"

test "opening a panel closes the menu":
  tap "menu-button"
  tap "panel-button"
  expect text "log" == "menu:closed-open;menu:open-closed;panel:closed-open;"
  tap "close"
  tap "close"
  expect text "log" == "menu:closed-open;menu:open-closed;panel:closed-open;panel:open-closed;"

test "a command opens and closes a panel once":
  tap "open"
  tap "open"
  tap "shut"
  tap "shut"
  expect text "log" == "panel:closed-open;panel:open-closed;"
"#;
    passes(source, tests);
}

/// The step says which style it cannot measure around. A box that the style cannot move
/// is measured as before.
#[test]
fn a_box_that_an_ignored_style_can_move_has_no_known_layout() {
    let source = r#"component App:
  view:
    column width=300 align-items="flex-start":
      column width=200 height=100 overflow="hidden":
        textarea value="long" aria-label="Note" field-sizing="content" testId="note"
        text "under" testId="under"
      column width=50 height=20 testId="after"
"#;
    let tests = |target: &str, value: &str| {
        format!("test \"measures\":\n  expect layout \"{target}\" {value}\n")
    };
    passes(source, &tests("after", "y == 100"));
    for target in ["note", "under"] {
        let outcome = run_fixture(source, &tests(target, "height == 1"));
        let said = outcome.result["tests"][0]["unknown"]
            .as_str()
            .unwrap_or_default();
        assert!(
            said.contains("`field-sizing` (app.contract:5)") && said.contains("line 2"),
            "{target}: {:#}",
            outcome.result
        );
    }
}

#[test]
fn a_refusal_gives_both_models_reasons_and_every_line() {
    let source = r#"component App:
  derive ids = ["a"]
  view:
    column:
      list virtualized=true height=200 estimated-item-height=20:
        for id in ids key=id:
          list virtualized=true height=100 estimated-item-height=20:
            for other in ids key=other:
              text other
"#;
    let outcome = run_fixture(source, "test \"starts\":\n  expect text \"out\" == \"\"\n");
    let rows = format!("{:?}", failures(&outcome));
    for said in ["With the web's rules", "With iOS's rules", "exact test web"] {
        assert!(rows.contains(said), "{said}: {rows}");
    }
    let named = "`list.nested-window` (app.contract:7)";
    assert_eq!(rows.matches(named).count(), 2, "{rows}");
}
