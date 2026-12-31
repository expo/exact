//! An edit that arrives after the page locked its field (LLP 1271.002 D3).
use super::*;

/// A field that a press on "Lock" locks and one on "Unlock" opens again.
fn page(field: &str, lock: &str) -> Window {
    let mut window = Window::open(&format!(
        r#"component App:
  state draft = "ab"
  state heard = 0
  state locked = false
  action type(value: string):
    draft = value
    heard = heard + 1
  action pasted(e: ClipboardEvent):
    heard = heard + 1
  action lock:
    locked = true
  action unlock:
    locked = false
  view:
    column width=300:
      {field} value=draft input=type paste=pasted {lock}=locked testId="field" aria-label="Field" width=200 height=40
      text draft testId="held"
      text `${{heard}}` testId="heard"
      button "Lock" press=lock testId="lock"
      button "Unlock" press=unlock testId="unlock"
"#
    ));
    window.click("field");
    window
}

/// Press a button while the messages of the field wait.
fn press(window: &mut Window, button: &str) {
    let node = window.node(button);
    window.display.host.press(node).unwrap();
}

/// What the app holds, what the page shows, and what the editor holds once the field can have it.
fn settled(window: &mut Window) -> [String; 3] {
    press(window, "unlock");
    window.send(Input::Expose);
    window.click("field");
    window.answer();
    let held = window.display.host.text("held").unwrap();
    [held, window.text("field"), window.draft().text()]
}

#[test]
fn an_edit_on_its_way_leaves_a_locked_field_as_it_was() {
    for field in ["input", "input type=\"password\"", "textarea"] {
        for lock in ["readonly", "disabled", "inert"] {
            for marked in [false, true] {
                let case = format!("{field} {lock} marked={marked}");
                let mut window = page(field, lock);
                let edits = ["c", "d"].map(|text| window.append(text));
                press(&mut window, "lock");
                for sent in edits {
                    let message = window.display.targets().field_input(sent, marked);
                    window.deliver(message);
                    assert_eq!(window.text("field"), "ab", "{case}");
                }
                if lock == "readonly" {
                    // The read-only editor takes the old text back and sends nothing.
                    let published = window.active().published;
                    let written = window.draft().receive(&published, 1000).unwrap();
                    assert_eq!((&*written.text, written.sent.is_none()), ("ab", true));
                }
                assert_eq!(settled(&mut window), ["ab"; 3], "{case}");
                assert_eq!(window.display.host.text("heard").unwrap(), "0", "{case}");
                // The open field takes the next edit.
                let sent = window.append("e");
                window.give(sent);
                window.answer();
                assert_eq!(settled(&mut window), ["abe"; 3], "{case}");
            }
        }
    }
}

#[test]
fn a_paste_on_its_way_leaves_a_locked_field_as_it_was() {
    for lock in ["readonly", "disabled", "inert"] {
        let mut window = page("input", lock);
        let paste = window.paste_at(0..1, "xyz");
        press(&mut window, "lock");
        window.deliver(paste);
        assert_eq!(window.text("field"), "ab", "{lock}");
        assert_eq!(settled(&mut window), ["ab"; 3], "{lock}");
        assert_eq!(window.display.host.text("heard").unwrap(), "0", "{lock}");
    }
}

/// "Save" clears this field and locks it. The page counts the submits.
fn cleared() -> Window {
    let mut window = Window::open(
        r#"component App:
  state draft = "ab"
  state saving = false
  state sent = 0
  action type(value: string):
    draft = value
  action send:
    sent = sent + 1
  action save:
    draft = ""
    saving = true
  action unlock:
    saving = false
  view:
    column width=300:
      input value=draft input=type submit=send readonly=saving testId="field" aria-label="Field" width=200 height=40
      text `${sent}` testId="sent"
      button "Save" press=save testId="save"
      button "Unlock" press=unlock testId="unlock"
"#,
    );
    window.click("field");
    window
}

#[test]
fn an_edit_from_before_a_write_that_locks_the_field_is_dropped() {
    let mut window = cleared();
    let late = window.append("c");
    press(&mut window, "save");
    window.give(late);
    press(&mut window, "unlock");
    window.send(Input::Expose);
    window.answer();
    assert_eq!([window.text("field"), window.draft().text()], ["", ""]);
}

#[test]
fn an_edit_made_again_on_the_locking_write_is_dropped_with_its_original() {
    let mut window = cleared();
    let late = window.append("c");
    press(&mut window, "save");
    // The write reaches the editor before the edit reaches the app.
    window.send(Input::Expose);
    let published = window.active().published;
    let written = window.draft().receive(&published, 1000).unwrap();
    let again = written.sent.unwrap();
    window.give(late);
    let published = window.active().published;
    let written = window.draft().receive(&published, 1000).unwrap();
    assert!(written.text.is_empty() && written.sent.is_none());
    press(&mut window, "unlock");
    window.give(again);
    window.answer();
    assert_eq!([window.text("field"), window.draft().text()], ["", ""]);
}

#[test]
fn enter_after_a_dropped_edit_submits_nothing() {
    let mut window = cleared();
    let late = window.append("c");
    let at = window.draft().submit();
    let early = window.display.targets().submit(late.field, 1, at);
    press(&mut window, "save");
    window.give(late);
    window.deliver(early);
    window.answer();
    assert_eq!(window.display.host.text("sent").unwrap(), "0");
    // Enter in the text that the person now sees submits it, as in a browser.
    window.enter();
    assert_eq!(window.display.host.text("sent").unwrap(), "1");
}

#[test]
fn enter_after_an_edit_made_again_and_then_dropped_submits_nothing() {
    let mut window = cleared();
    let late = window.append("c");
    window.draft().submit();
    press(&mut window, "save");
    // The write reaches the editor before the edit reaches the app.
    window.send(Input::Expose);
    let published = window.active().published;
    let written = window.draft().receive(&published, 1000).unwrap();
    assert!(written.sent.is_some() && written.submit);
    window.draft().submit();
    window.give(late);
    window.answer();
    assert_eq!(window.display.host.text("sent").unwrap(), "0");
}
