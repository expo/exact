//! Each input step in a real browser, over an app that writes the events it receives into `seen`.
use super::{run, wrong_lines};

/// The browser reports the lines marked `// wrong`, and no others.
fn check(app: &str, module: &str, suite: &str) {
    let files: super::super::Files = &[
        (
            "app.json",
            br#"{"app":{"id":"example.test","name":"Test"}}"#,
        ),
        ("app.contract", app.as_bytes()),
        ("app.ts", module.as_bytes()),
        ("app.test.contract", suite.as_bytes()),
    ];
    let (out, _) = run("exact test web", files);
    let lines: Vec<_> = (out.findings.iter())
        .map(|f| (f.id.as_str(), f.range.as_ref().unwrap().line))
        .collect();
    assert_eq!(lines, wrong_lines(suite), "{:#?}", out.findings);
    // A wrong line names what the failure must say.
    for (line, finding) in suite
        .lines()
        .filter(|line| line.contains("// wrong"))
        .zip(&out.findings)
    {
        let says = line.split_once("// wrong: ").map_or("", |(_, says)| says);
        assert!(finding.message.contains(says), "{line}: {finding:#?}");
    }
}

const POINTER: &str = r##"style Lit:
  background-color="#ffffff"
  &:hover:
    background-color="#ff0000"
routes nav:
  tab home "/":
    detail "/detail"
component App:
  state seen = ""
  state size = 1e308
  action pressed(e: MouseEvent):
    seen = seen + `press ${e.offsetX},${e.offsetY} ${e.shiftKey} ${e.metaKey};`
  action key(k: string):
    seen = seen + `key ${k};`
  action twice:
    seen = seen + "twice;"
  action menu:
    seen = seen + "menu;"
  action turned(e: WheelEvent):
    seen = seen + `wheel ${e.deltaX},${e.deltaY};`
  action over(on: bool):
    seen = seen + `hover ${on};`
  action refuse:
    size = size + size
  action go:
    nav = push(nav, "/detail")
  view:
    column width=400:
      text seen testId="seen" height=20
      text `${size}` testId="size"
      text top(nav).name testId="route"
      button "Map" testId="map" press=pressed keydown=key width=100 height=40 appearance="none"
      box testId="spot" width=80 height=30 hover=over class=Lit
      box testId="double" width=80 height=20 gesture="tap(taps=2)" dblclick=twice
      box testId="menu" width=80 height=20 contextmenu=menu
      box testId="wheel" width=80 height=20 wheel=turned
      button "Off" testId="off" press=twice disabled=true
      button "Refuse" testId="refuse" press=refuse
      button "Go" testId="go" press=go
      box position="relative" width=100 height=30:
        button "Under" testId="under" press=twice width=100 height=30
        box testId="cover" position="absolute" inset=0
      box position="relative" width=100 height=30:
        button "Ghost" testId="ghost" press=twice width=100 height=30 pointer-events="none"
      row:
        button "Tip" testId="tip" interestfor="hint" aria-describedby="hint"
        text "Saves the note" id="hint" testId="hint" role="tooltip" popover="hint"
      list testId="feed" virtualized=true height=120 estimated-item-height=40:
        for id in range(200).map(i => `row-${i}`) key=id:
          row height=40:
            text id testId=id
      box height=2000
      button "Far" testId="far" press=twice
"##;

#[test]
#[ignore = "real browser pointer input"]
fn seeded_web_pointer_steps_reach_the_page() {
    let suite = r#"test "a point":
  tap "map" at 20 30
  expect text "seen" == "press 20,30 false false;"
  tap "map" at 20 300 // wrong: takes the pointer
test "held keys":
  tap "map" modifiers "Shift+Meta"
  expect text "seen" == "press 50,20 true true;"
  tap "map"
  expect text "seen" == "press 50,20 true true;press 50,20 false false;"
test "hover":
  remember screenshot "spot" at 10 10 size 8 8 as rest
  tap "spot" hover
  expect text "seen" == "hover true;"
  expect screenshot "spot" at 10 10 size 8 8 matches rest // wrong
test "a hover lasts until the pointer moves":
  tap "spot" hover
  clock +500
  expect text "seen" == "hover true;"
  tap "menu" hover
  expect text "seen" == "hover true;hover false;"
test "a hint":
  expect layout "hint" height >= 1 // wrong: no layout box
test "a hint after its delay":
  tap "tip" hover
  clock +400
  expect layout "hint" height >= 1
test "double":
  tap "double" dblclick
  expect text "seen" == "twice;"
  tap "off" dblclick // wrong: the control is disabled
test "context menu":
  tap "menu" contextmenu
  expect text "seen" == "menu;"
"#;
    check(POINTER, "", suite);
}

#[test]
#[ignore = "real browser pointer input"]
fn seeded_web_wheel_and_scroll_steps_move_the_page() {
    let suite = r#"test "wheel":
  tap "wheel" wheel 3 40
  expect text "seen" == "wheel 3,40;"
test "wheel over a list":
  tap "feed" wheel 0 200
  expect layout "row-5" top == layout "feed" top within 0.5
test "a row by its key":
  expect tree missing "row-150"
  tap "feed" into "row-150"
  expect layout "row-150" bottom <= layout "feed" bottom
  expect layout "row-150" top >= layout "feed" top
  tap "feed" into "row-900" // wrong: a row with the key "row-900"
test "below the fold":
  tap "far" hover // wrong: `scroll`
test "scroll":
  scroll "far"
  tap "far" at 5 5
  expect text "seen" == "twice;"
test "history":
  tap "go"
  expect text "route" == "detail"
  tap "go" history -1
  expect text "route" == "home"
  tap "go" history 1
  expect text "route" == "detail"
  tap "go" history 1 // wrong: no such entry
test "a missing node":
  tap "nothing" hover // wrong: mounted test id
"#;
    check(POINTER, "", suite);
}

#[test]
#[ignore = "real browser pointer input"]
fn seeded_web_pointer_steps_hit_what_the_browser_hits() {
    let suite = r#"test "covered":
  tap "under" hover // wrong: "cover" is in front
test "without pointer events":
  tap "ghost" at 5 5 // wrong: `pointer-events: none`
test "refusals":
  tap "refuse" expect refusal
  tap "off" expect refusal
  tap "off" contextmenu expect refusal
  tap "map" expect refusal // wrong: accepted
test "a refused double click":
  tap "refuse" dblclick // wrong: refused
"#;
    check(POINTER, "", suite);
}
