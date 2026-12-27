//! Dialogs in the terminal: input over an inert page, `bind`, commands and focus
//! (LLP 1211 D3, LLP 1259.003 "Dialog lifetime").
use exact_scene::Text;
use exact_terminal::{Host, Key, Mode, MouseEvent, MouseKind};

const SRC: &str = r#"component App:
  state pending: string? = none
  state closes = ""
  state sure = false
  state kept = false
  action ask:
    pending = some("A")
  action next:
    pending = some("B")
  action confirm:
    sure = true
  action leave:
    close("remove")
  action keep:
    kept = !kept
  action cancel:
    if kept:
      preventDefault()
  action finish:
    closes = `${closes}${pending ?? "?"}${sure};`
    sure = false
  action edit:
    showModal("plain")
    focus("name")
  action stay:
    preventDefault()
  view:
    column width="100%" height="100%" inert=(pending != none):
      button "Other" id="other"
      button "Ask" id="ask" press=ask
      button "Stay" id="stay" press=stay commandfor="plain" command="show-modal"
      button "Plain" id="plain-open" commandfor="plain" command="show-modal"
      button "Edit" id="edit" press=edit
      text `${pending ?? "none"} ${closes}` id="state"
      dialog id="remove" bind=pending cancel=cancel close=finish width="30ch" height="8lh" aria-label="Remove":
        button "Cancel" id="cancel" commandfor="remove" command="close"
        button "Inert" id="inert" inert=true press=confirm
        button "Disabled" id="disabled" disabled=true commandfor="remove" command="close"
        button "Remove" id="yes" press=confirm commandfor="remove" command="close"
        button "Leave" id="leave" press=leave
        button "Next" id="next" press=next
        button "Keep" id="keep" press=keep
      dialog id="plain" width="30ch" height="3lh" aria-label="Plain":
        button "Request" id="request" commandfor="plain" command="request-close"
        button "Name" id="name"
"#;

struct App(Host);

impl App {
    fn new() -> Self {
        let plan = contract::compile_terminal(SRC).unwrap_or_else(|e| panic!("{e}"));
        let mut host = Host::boot(plan, "/", (), (), Mode::Fullscreen, 60, 14).unwrap();
        host.frame();
        Self(host)
    }

    fn node(&self, id: &str) -> u32 {
        self.0.find_by_id(id).unwrap()
    }

    fn key(&mut self, name: &'static str) {
        self.0.handle_key(Key::Named(name)).unwrap();
        self.0.frame();
    }

    /// Move the focus to a control with Tab.
    fn tab_to(&mut self, id: &str) {
        for _ in 0..10 {
            if self.0.focused() == Some(self.node(id)) {
                return;
            }
            self.key("Tab");
        }
        panic!("Tab does not reach {id}");
    }

    fn enter(&mut self, id: &str) {
        self.tab_to(id);
        self.key("Enter");
    }

    /// Click the words on the screen, whether or not a control takes the click.
    fn click(&mut self, words: &str) {
        let screen = self.0.frame().grid.text();
        let (row, line) = (screen.lines().enumerate())
            .find(|(_, line)| line.contains(words))
            .unwrap_or_else(|| panic!("{words} is not in\n{screen}"));
        let col = line.find(words).unwrap() as i32;
        let (row, kind) = (row as i32, MouseKind::Down);
        self.0.handle_mouse(MouseEvent { kind, col, row }).unwrap();
        self.0.frame();
    }

    #[track_caller]
    fn is(&self, open: &[&str], focus: &str, state: &str) {
        assert_eq!(self.0.companion().open_modals, open);
        assert_eq!(self.0.focused(), Some(self.node(focus)), "focus on {focus}");
        let text = &self.0.snapshot().row::<Text>(self.node("state")).unwrap().1;
        assert_eq!(text.trim_end(), state.trim_end());
    }
}

#[test]
fn a_bound_dialog_over_an_inert_page_takes_keys_and_clicks_and_returns_the_focus() {
    let mut app = App::new();
    let mut closes = String::new();
    type Close = fn(&mut App);
    let ways: [(Close, &str); 5] = [
        (|app| app.key("Enter"), "Afalse;"),
        (|app| app.click("Cancel"), "Afalse;"),
        (|app| app.key("Escape"), "Afalse;"),
        (|app| app.enter("yes"), "Atrue;"),
        (|app| app.click("Leave"), "Afalse;"),
    ];
    for (close, event) in ways {
        app.enter("ask");
        app.is(&["remove"], "cancel", &format!("A {closes}"));
        let order = ["cancel", "yes", "leave", "next", "keep"].map(|id| app.node(id));
        assert_eq!(app.0.focusable_order(), order);
        // Neither a control of the page nor an inert or disabled one takes a click.
        for words in ["Other", "Inert", "Disabled"] {
            app.click(words);
            app.is(&["remove"], "cancel", &format!("A {closes}"));
        }
        close(&mut app);
        closes.push_str(event);
        app.is(&[], "ask", &format!("none {closes}"));
    }
}

#[test]
fn a_prevented_cancel_keeps_the_dialog_and_its_item() {
    let mut app = App::new();
    app.enter("ask");
    app.enter("keep");
    app.key("Escape");
    app.is(&["remove"], "keep", "A");
    app.enter("keep");
    app.key("Escape");
    app.is(&[], "ask", "none Afalse;");
}

#[test]
fn a_replaced_item_opens_the_dialog_anew_and_returns_the_focus_to_the_page() {
    let mut app = App::new();
    app.enter("ask");
    app.enter("next");
    app.is(&["remove"], "cancel", "B");
    app.key("Enter");
    app.is(&[], "ask", "none Bfalse;");
}

#[test]
fn a_command_opens_and_closes_a_dialog_unless_the_press_prevents_it() {
    let mut app = App::new();
    app.enter("stay");
    app.is(&[], "stay", "none");
    app.enter("plain-open");
    app.is(&["plain"], "request", "none");
    app.key("Enter");
    app.is(&[], "plain-open", "none");
    // The action can choose where the focus goes in the dialog.
    app.enter("edit");
    app.is(&["plain"], "name", "none");
    app.key("Escape");
    app.is(&[], "edit", "none");
}
