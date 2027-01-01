use super::*;

#[test]
fn android_check_warns_about_each_keyboard_event_it_does_not_send() {
    let source = r#"component App:
  state last = ""
  action pressed(key: string):
    last = key
  action done:
    last = ""
  view:
    main keycapture=pressed:
      input keydown=pressed keyup=pressed submit=done aria-label="Guess"
      button "Hold" press=done keyup=pressed
      column role="spinbutton" tabindex=0 keydown=pressed aria-label="Boxes" aria-valuenow="1"
      view tabindex=0 keyup=pressed role="group" aria-label="Hint"
      input type="checkbox" keydown=pressed aria-label="Loud"
      text last
"#;
    let warned = |command| {
        let out = run_app(command, source);
        assert_eq!(out.exit_code, 0, "{:?}", out.findings);
        let read = |f: &exact_diag::Diagnostic| {
            assert_eq!(f.id, "check.warning", "{f:?}");
            let event = f.message.split('`').nth(1).unwrap().to_owned();
            (f.range.as_ref().unwrap().line, event)
        };
        out.findings.iter().map(read).collect::<Vec<_>>()
    };
    // A field takes keys, so the `keycapture` around it runs.
    let expected = [(10, "keyup"), (13, "keydown")];
    let expected = expected.map(|(line, event)| (line, event.to_owned()));
    assert_eq!(warned("exact check android"), expected);
    assert!(warned("exact check macos").is_empty());
}

#[test]
fn android_check_accepts_the_keys_of_a_canvas_and_of_what_is_around_it() {
    let warned = |tab: &str, action: &str| {
        let source = format!(
            r#"component App:
  state last = ""
  action pressed(key: string{action}
  action outer(key: string):
    last = key
  view:
    main keydown=outer keycapture=outer:
      canvas{tab} keydown=pressed aria-label="Terminal" height=60
      view{tab} keydown=pressed height=60:
        text last
"#
        );
        let out = run_app("exact check android", &source);
        assert_eq!(out.exit_code, 0, "{:?}", out.findings);
        let event = |f: &exact_diag::Diagnostic| f.message.split('`').nth(1).unwrap().to_owned();
        out.findings.iter().map(event).collect::<Vec<_>>()
    };
    let record = ", e: KeyboardEvent):\n    last = key";
    assert!(warned(" tabindex=0", record).is_empty());
    let stops = "):\n    stopPropagation()";
    assert!(warned(" tabindex=0", stops).is_empty());
    // An action that takes only the name keeps the key from `main`.
    assert_eq!(warned(" tabindex=0", "):\n    last = key"), ["keydown"]);
    // Nothing here can take the focus. The check names an event once.
    assert_eq!(warned("", record), ["keydown", "keycapture"]);
}

#[test]
fn android_check_names_a_keyboard_event_once_with_its_places() {
    let source = r#"component App:
  state code = ""
  action type(v: string):
    code = v
  action named(k: string):
    code = k
  view:
    column keyup=named:
      Field(name="One", value=code, type=type, named=named)
      Field(name="Two", value=code, type=type, named=named)
      button "Place" press=type("") keydown=named
component Field(name: string, value: string, type: action(string), named: action(string)):
  view:
    button name press=type(value) keydown=named
"#;
    let out = run_app("exact check android", source);
    let lines = |f: &exact_diag::Diagnostic| -> Vec<usize> {
        let places = f.range.iter().chain(f.related.iter().map(|loc| &loc.range));
        places.map(|range| range.line).collect()
    };
    let found: Vec<_> = out.findings.iter().map(lines).collect();
    // A component used twice is written in one place.
    assert_eq!(found, [vec![8], vec![11, 14]], "{:?}", out.findings);
}
