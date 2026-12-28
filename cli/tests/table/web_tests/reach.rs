//! A step scrolls to its control where a person can, and says why where a person cannot.
use super::{gestures::check, MANIFEST};

#[test]
#[ignore = "launches a browser"]
fn seeded_a_step_scrolls_only_where_a_person_can() {
    let app = r#"component App:
  state seen = ""
  state scrolls = 0
  state draft = ""
  action press(name: string):
    seen = name
  action edit(value: string):
    draft = value
  action moved(left: number, top: number):
    scrolls = scrolls + 1
  view:
    column width=400:
      text seen testId="seen"
      scroll testId="port" height=100 scroll=moved:
        column:
          box height=900
          button "Deep" testId="deep" press=press("deep")
      scroll testId="side" width=200 height=60 overflow-x="auto" overflow-y="hidden":
        row width=900:
          box width=700 height=20
          button "Aside" testId="aside" press=press("aside")
      column testId="shut" height=60 overflow="hidden":
        box height=300 flex-shrink=0
        button "Lost" testId="lost" press=press("lost") flex-shrink=0
      column testId="gone" display="none":
        button "None" testId="none" press=press("none")
      box height=2000
      box position="relative" width=100 height=30:
        button "Under" testId="under" press=press("under") width=100 height=30
        box testId="cover" position="absolute" inset=0
      input value=draft input=edit aria-label="Far" testId="far"
      button "Last" testId="last" press=press("last")
      box height=200
      box testId="bar" position="fixed" left=0 bottom=0 width=400 height=80
"#;
    let suite = r#"test "a box below the fold":
  size 400x700
  tap "deep"
  expect text "seen" == "deep"
  expect state scrolls == 0 // wrong: got 1
test "a box to the side":
  size 400x700
  tap "aside"
  expect text "seen" == "aside"
test "the page":
  size 400x700
  type "far" "Tea"
  expect state draft == "Tea"
  tap "side" hover
  tap "far" dblclick
test "from under a bar":
  size 400x700
  tap "last"
  expect text "seen" == "last"
test "a box that a person cannot scroll":
  size 400x700
  tap "lost" // wrong: "shut" hides it, and a person cannot scroll there
test "a scroll step":
  size 400x700
  scroll "lost" // wrong: "shut" hides it, and a person cannot scroll there
test "a hidden control":
  tap "none" // wrong: reveal the control
test "a covered control":
  size 400x700
  tap "under" // wrong: another element covered the control center
test "a point stays where the test left it":
  size 400x700
  tap "last" at 5 5 // wrong: Bring it into view with `scroll`
"#;
    check(
        &[
            ("app.json", MANIFEST.as_bytes()),
            ("app.contract", app.as_bytes()),
        ],
        suite,
    );
}
