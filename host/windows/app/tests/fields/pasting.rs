//! `paste` on a field, with a string for the clipboard (LLP 1271.002 D3).
use super::*;
use exact_windows::field::Copied;
use exact_windows_editor::Edit;

impl Window {
    /// Paste over a range of the text, as the editor does. The message is sent later.
    pub(super) fn paste_at(
        &mut self,
        at: std::ops::Range<usize>,
        text: &str,
    ) -> exact_windows::Message {
        let copied = Copied {
            text: text.into(),
            html: Some(format!("<b>{text}</b>")),
        };
        let field = self.active().face.field;
        let edit = Edit {
            field,
            displayed: 0,
            revision: 0,
            replaced: at,
            inserted: text.into(),
            composing: false,
        };
        let sent = self.draft().paste(edit);
        self.display.targets().paste(field, copied, Some(sent))
    }

    fn paste(&mut self, text: &str) {
        let end = self.draft().text().encode_utf16().count();
        let message = self.paste_at(end..end, text);
        self.deliver(message);
        self.answer();
    }

    /// What the app holds, what the page shows and what the editor holds.
    fn everywhere(&mut self, name: &str) -> [String; 3] {
        let held = self.display.host.text("held").unwrap_or_default();
        [held, self.text(name), self.draft().text()]
    }
}

fn page(paste: &str, field: &str) -> Window {
    let mut window = Window::open(&format!(
        r#"component App:
  state draft = "ab"
  state log = ""
  action type(value: string):
    draft = value
    log = `${{log}}input:${{value}} `
  action pasted(e: ClipboardEvent):
    log = `${{log}}paste:${{e.text}} `
{paste}
  view:
    column width=300:
      {field} value=draft input=type paste=pasted testId="field" id="field" aria-label="Field" width=200 height=40
      input testId="other" aria-label="Other" width=200 height=32
      text draft testId="held"
      text log testId="log"
"#
    ));
    window.click("field");
    window
}

#[test]
fn a_paste_is_heard_before_the_text_goes_in() {
    for field in ["input", "textarea", "textarea markup=\"markdown\""] {
        let mut window = page("", field);
        assert_eq!(window.active().pastes, Some(false));
        window.paste("狐🦊");
        assert_eq!(window.everywhere("field"), ["ab狐🦊"; 3], "{field}");
        let log = window.display.host.text("log").unwrap();
        assert_eq!(log.trim(), "paste:狐🦊 input:ab狐🦊", "{field}");
    }
    let mut window = page("", "input");
    window.click("other");
    assert_eq!(window.active().pastes, None);
}

#[test]
fn an_action_keeps_the_text_out_and_the_selection_stays() {
    let mut window = page("    preventDefault()", "input");
    let message = window.paste_at(0..1, "xyz");
    window.deliver(message);
    let published = window.active().published;
    let written = window.draft().receive(&published, 1000).unwrap();
    assert_eq!(written.restored, Some(0..1));
    assert_eq!(window.everywhere("field"), ["ab"; 3]);
    let log = window.display.host.text("log").unwrap();
    assert_eq!(log.trim(), "paste:xyz", "no `input` follows");
    // The next edit is the app's again.
    let sent = window.append("c");
    window.give(sent);
    assert_eq!(window.everywhere("field"), ["abc"; 3]);
}

#[test]
fn an_action_can_put_its_own_text_in_place_of_the_paste() {
    let own = "    draft = e.text.replaceAll(\" \", \"\")";
    let mut window = page(&format!("{own}\n    preventDefault()"), "input");
    window.paste("4 2 4 2");
    assert_eq!(window.everywhere("field"), ["4242"; 3]);
    // Without `preventDefault()` the paste follows what the action wrote.
    let mut window = page("    draft = \"new \"", "input");
    window.paste("text");
    assert_eq!(window.everywhere("field"), ["new text"; 3]);
}

#[test]
fn text_typed_before_the_answer_survives_a_refused_paste() {
    let mut window = page("    preventDefault()", "input");
    let paste = window.paste_at(2..2, "pasted");
    let first = window.append("c");
    let second = window.append("d");
    window.deliver(paste);
    window.give(first);
    window.give(second);
    window.answer();
    assert_eq!(window.everywhere("field"), ["abcd"; 3]);
}

#[test]
fn enter_submits_after_a_refused_paste() {
    let source = |own: &str| {
        format!(
            r#"component App:
  state draft = "ab"
  state log = ""
  action type(value: string):
    draft = value
  action send:
    log = `${{log}}${{draft}} `
    draft = ""
  action pasted(e: ClipboardEvent):
    preventDefault()
    {own}
  view:
    column width=300:
      input value=draft input=type submit=send paste=pasted testId="field" aria-label="Field" width=200 height=40
      text log testId="log"
"#
        )
    };
    for (own, first) in [("log = \"\"", "ab"), ("draft = \"own\"", "own")] {
        let mut window = Window::open(&source(own));
        window.click("field");
        // Enter comes before the answer to the paste.
        let paste = window.paste_at(2..2, "xyz");
        let field = window.active().face.field;
        let at = window.draft().submit();
        let early = window.display.targets().submit(field, 1, at);
        window.deliver(paste);
        window.deliver(early);
        window.answer();
        window.answer();
        let log = |window: &Window| {
            window
                .display
                .host
                .text("log")
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        assert_eq!(log(&window), first, "once");
        // Enter comes after it, in a field that holds what the app wrote.
        let sent = window.append("c");
        window.give(sent);
        window.answer();
        let paste = window.paste_at(1..1, "xyz");
        window.deliver(paste);
        window.answer();
        let second = window.text("field");
        window.enter();
        window.answer();
        window.answer();
        let expected = match own.starts_with("log") {
            true => second,
            false => format!("{first} {second}"),
        };
        assert_eq!(log(&window), expected);
    }
}

#[test]
fn a_paste_that_the_field_has_no_room_for_is_still_heard() {
    let mut window = page("", "input maxlength=2");
    let field = window.active().face.field;
    let copied = Copied {
        text: "123456".into(),
        html: None,
    };
    let message = window.display.targets().paste(field, copied, None);
    window.deliver(message);
    let log = window.display.host.text("log").unwrap();
    assert_eq!(log.trim(), "paste:123456");
    assert_eq!(window.everywhere("field"), ["ab"; 3]);
}

#[test]
fn a_locked_or_retired_field_hears_no_paste() {
    let mut window = Window::open(
        r#"component App:
  state open = true
  state locked = false
  state log = ""
  action pasted(e: ClipboardEvent):
    log = e.text
  action lock:
    locked = true
  action leave:
    open = false
  view:
    column width=300:
      if open:
        input readonly=locked paste=pasted testId="field" aria-label="Field" width=200 height=32
      text `log ${log}` testId="log"
      button "Lock" press=lock testId="lock"
      button "Leave" press=leave testId="leave"
"#,
    );
    for button in ["lock", "leave"] {
        window.click("field");
        let paste = window.paste_at(0..0, "late");
        window.display.host.press(window.node(button)).unwrap();
        window.deliver(paste);
        assert_eq!(window.display.host.text("log").as_deref(), Some("log "));
    }
}

#[test]
fn an_action_reads_the_formatted_text() {
    let mut window = page("    log = e.html ?? \"none\"", "textarea");
    assert_eq!(window.active().pastes, Some(true));
    window.paste("x");
    let log = window.display.host.text("log").unwrap();
    assert_eq!(log.trim(), "<b>x</b>input:abx");
    let field = window.active().face.field;
    let copied = Copied {
        text: "y".into(),
        html: None,
    };
    let message = window.display.targets().paste(field, copied, None);
    window.deliver(message);
    assert_eq!(window.display.host.text("log").as_deref(), Some("none"));
}

#[test]
fn a_paste_can_move_on_to_the_next_field() {
    let mut window = page("    focus(\"other\")", "input");
    let paste = window.paste_at(2..2, "12");
    window.deliver(paste);
    assert_eq!(window.display.host.focus(), Some(window.node("other")));
    assert_eq!(window.text("field"), "ab12");
    assert_eq!(window.display.host.text("held").as_deref(), Some("ab12"));
}

#[test]
fn blur_with_an_id_leaves_only_that_field() {
    let source = |body: &str| {
        format!(
            r#"component App:
  state log = ""
  action note(what: string):
    log = `${{log}}${{what}} `
  action go:
    {body}
  view:
    column width=300:
      input id="draft" testId="draft" blur=note("draft") aria-label="Draft" width=200 height=32
      input id="title" testId="title" blur=note("title") aria-label="Title" width=200 height=32
      button "Save" id="save" testId="save" retainFocus=true press=go
      text log testId="log"
"#
        )
    };
    for (body, from, to, heard) in [
        ("blur(\"draft\")", "draft", None, "draft"),
        ("blur(\"draft\")", "title", Some("title"), ""),
        ("blur(\"draft\")", "save", Some("save"), ""),
        ("blur(\"save\")", "save", None, ""),
        ("blur(\"nothing\")", "draft", Some("draft"), ""),
        ("blur()", "title", None, "title"),
        (
            "focus(\"title\")\n    blur(\"draft\")",
            "draft",
            Some("title"),
            "draft",
        ),
        (
            "focus(\"missing\")\n    blur(\"draft\")",
            "draft",
            None,
            "draft",
        ),
        (
            "focus(\"title\")\n    focus(\"missing\")\n    blur(\"title\")",
            "draft",
            None,
            "draft",
        ),
        (
            "blur(\"draft\")\n    focus(\"title\")",
            "draft",
            Some("title"),
            "draft",
        ),
        (
            "focus(\"title\")\n    blur(\"title\")",
            "draft",
            None,
            "draft",
        ),
    ] {
        let mut window = Window::open(&source(body));
        let node = window.node(from);
        window.display.host.set_focus(Some(node));
        window.send(Input::Expose);
        window.display.host.press(window.node("save")).unwrap();
        window.send(Input::Expose);
        let to = to.map(|name| window.node(name));
        assert_eq!(window.display.host.focus(), to, "{body} from {from}");
        let log = window.display.host.text("log").unwrap_or_default();
        assert_eq!(log.trim(), heard, "{body} from {from}");
    }
}

/// The reporter's field: Tab, a press elsewhere, a closed dialog and another window.
#[test]
fn every_way_out_of_a_field_is_heard_in_the_order_of_the_web() {
    let mut window = Window::open(
        r#"component App:
  state log = ""
  action left(e: FocusEvent):
    log = `${log}${e.target}>${e.relatedTarget ?? "-"} `
  action entered(e: FocusEvent):
    log = `${log}${e.target}<${e.relatedTarget ?? "-"} `
  action ask:
    showModal("ask")
  action done:
    close("ask")
  view:
    column width=300:
      input id="a" testId="a" focus=entered blur=left aria-label="A" width=200 height=32
      input id="b" testId="b" focus=entered blur=left aria-label="B" width=200 height=32
      button "Ask" id="open" testId="open" press=ask
      box testId="page" width=300 height=20
      text log testId="log"
      dialog id="ask" aria-label="Ask":
        column:
          input id="c" testId="c" focus=entered blur=left aria-label="C" width=200 height=32
          button "Done" testId="done" press=done
"#,
    );
    let heard = |window: &mut Window, expected: &str| {
        window.send(Input::Expose);
        window.send(Input::Expose);
        let log = window.display.host.text("log").unwrap_or_default();
        assert!(log.trim().ends_with(expected), "{expected:?} in {log:?}");
    };
    window.key("Tab");
    heard(&mut window, "a<-");
    window.key("Tab");
    heard(&mut window, "a>b b<a");
    let at = window.node("page");
    let shown = window.display.host.presented().unwrap();
    let bottom = shown
        .controls
        .iter()
        .map(|c| c.rect.y + c.rect.h)
        .max()
        .unwrap();
    assert!(window.display.host.snapshot().item(at).is_some());
    window.send(Input::Down(250, bottom + 4));
    window.send(Input::Up(250, bottom + 4));
    heard(&mut window, "b>-");
    window.click("open");
    window.send(Input::Expose);
    window.click("c");
    heard(&mut window, "c<open");
    window.click("done");
    heard(&mut window, "c<open c>-");
    window.click("a");
    window.display.follow_keyboard(false);
    heard(&mut window, "a>-");
    window.display.follow_keyboard(true);
    heard(&mut window, "a<-");
}
