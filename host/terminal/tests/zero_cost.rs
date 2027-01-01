//! Zero-cost isolation and W1 seeded verification for `host/terminal` (LLP 1211 D2–D3, P9).

use exact_core_plan::StyleColumn;
use exact_terminal::{Host, Key, Mode, MouseEvent, MouseKind, Vt};
use std::time::{Duration, Instant};

#[test]
fn non_terminal_links_refuse_terminal_surface_and_surface_sample() {
    let source = r#"
type Terminal = {
  mode: string,
  printed: string,
  seq: number,
}

component App:
  resource t = exactSurface("terminal") as shape Terminal
  view:
    column width="100%":
      text t.mode
"#;
    let plan = contract::compile_terminal(source).expect("compile terminal plan");

    // Non-terminal Web, iOS, and Material links must refuse terminal plans (`surface.non-gui`).
    // (Wave 4B admits `exactSurface("world")` via host_facts on GUI links, so P9 terminal
    // zero-cost is verified both by `surface.non-gui` refusal and by checking generated
    // GUI links never reference `with_terminal_surface` or `driver_terminal`.)
    for col in [StyleColumn::Web, StyleColumn::Ios, StyleColumn::Material] {
        let links = exact_core_link::dynamic(col);
        let admission = links.admit(&plan).expect("inspect plan");
        assert!(
            admission.missing.contains_key("surface.non-gui"),
            "expected surface.non-gui refusal for {col:?}, got {:?}",
            admission.missing
        );
    }

    let gui_plan =
        contract::compile("component Hello\n  view\n    text \"hi\"\n").expect("compile gui plan");
    let gui_links = exact_core_link::emit(&gui_plan).expect("emit gui links");
    assert!(
        !gui_links.contains("with_terminal_surface") && !gui_links.contains("driver_terminal"),
        "non-terminal links must not reference terminal hooks:\n{gui_links}"
    );

    // Terminal links admit both `surface = "terminal"` and `exactSurface("terminal")`.
    let term_links = exact_core_link::terminal();
    let term_admission = term_links.admit(&plan).expect("inspect terminal plan");
    assert!(
        term_admission.missing.is_empty(),
        "terminal links must admit terminal surface and exactSurface(\"terminal\"), missing: {:?}",
        term_admission.missing
    );
    let term_emitted = exact_core_link::emit_terminal_module(&plan).expect("emit terminal module");
    assert!(
        term_emitted.contains("with_terminal_surface"),
        "terminal links must select synchronous terminal surface projection:\n{term_emitted}"
    );
}

#[test]
fn seeded_post_flush_arming_blocks_unshown_shortcut_press() {
    let source = r#"
component App
  state open = false
  state fired = 0
  action reveal
    open = true
  action fire
    fired = fired + 1
  view
    column width="100%"
      button press=reveal aria-keyshortcuts="r" testId="reveal"
        text "Reveal"
      if open
        button press=fire aria-keyshortcuts="f" testId="fire"
          text `Fired ${fired}`
"#;
    let plan = contract::compile_terminal(source).expect("compile arming test");
    let mut host = Host::boot(plan, "/", (), (), Mode::Fullscreen, 40, 10).expect("boot");
    let mut vt = Vt::new(&host);
    vt.render(&mut host);

    // Reveal the second button without flushing the new frame yet.
    host.handle_key(Key::Char('r')).expect("press r");
    let fire_node = host.find_by_test_id("fire").expect("fire mounted");
    assert!(
        !host.is_armed(fire_node),
        "newly mounted shortcut must not be armed before frame flush"
    );

    // Pressing `f` before flush must be ignored (seeded refusal of typed-ahead activation).
    host.handle_key(Key::Char('f')).expect("typed-ahead f");
    vt.render(&mut host);
    assert!(
        vt.text(false).contains("Fired 0"),
        "unflushed shortcut must not fire:\n{}",
        vt.text(false)
    );

    // After flush, `f` is armed and increments `fired`.
    assert!(host.is_armed(fire_node));
    host.handle_key(Key::Char('f')).expect("armed f");
    vt.render(&mut host);
    assert!(
        vt.text(false).contains("Fired 1"),
        "armed shortcut fires after flush:\n{}",
        vt.text(false)
    );
}

const QUESTION: &str = r#"component App:
  state draft = ""
  state asking = false
  state answer = "none"
  action write(value: string):
    draft = value
  action onKey(key: string):
    if key == "Enter":
      asking = true
  action pick(choice: string):
    answer = choice
    asking = false
  view:
    column width="100%" height="100%":
      button "First" id="first" press=pick("first")
      input id="prompt" value=draft input=write keydown=onKey disabled=asking aria-label="Prompt"
      if asking:
        button "Yes" id="yes" press=pick("yes") aria-keyshortcuts="1 t"
        button "No" id="no" press=pick("no") aria-keyshortcuts="Escape 3"
      button "Last" id="last" press=pick("last")
      text answer id="answer"
"#;

/// An app whose question replaces the field in which a person has just pressed Enter.
struct Question {
    host: Host,
    sent: Instant,
}

impl Question {
    /// The app disables the field, or removes it.
    fn both() -> [Self; 2] {
        let field = "      input id=\"prompt\"";
        let removed = format!("      if !asking:\n  {field}");
        [QUESTION.to_owned(), QUESTION.replace(field, &removed)].map(|source| {
            let plan = contract::compile_terminal(&source).unwrap();
            let mut host = Host::boot(plan, "/", (), (), Mode::Fullscreen, 40, 10).unwrap();
            host.frame();
            let mut app = Self {
                host,
                sent: Instant::now(),
            };
            app.typed("ls\n");
            app
        })
    }

    fn key(&mut self, key: Key, at: Instant) {
        self.host.handle_key_at(key, at).unwrap();
        self.host.frame();
    }

    fn keys(&mut self, text: &str, at: Instant) {
        for c in text.chars() {
            let key = match c {
                '\n' => Key::Named("Enter"),
                '\t' => Key::Named("Tab"),
                '\x1b' => Key::Named("Escape"),
                c => Key::Char(c),
            };
            self.key(key, at);
        }
    }

    /// Keys that come as fast as the Enter that sent the prompt.
    fn typed(&mut self, text: &str) {
        self.keys(text, self.sent);
    }

    fn after_a_pause(&mut self, text: &str) {
        self.keys(text, Instant::now() + Duration::from_secs(1));
    }

    fn answer(&self) -> &str {
        let node = self.host.find_by_id("answer").unwrap();
        let text = self.host.snapshot().row::<exact_scene::Text>(node);
        text.unwrap().1.trim_end()
    }

    fn focused(&self) -> Option<&str> {
        let node = self.host.companion().node(self.host.focused()?)?;
        node.id.as_deref()
    }
}

/// Keys that a person who has not seen the question may type.
const TYPED: [&str; 4] = ["and then", "\n", "1", "\t \n"];

#[test]
fn typing_presses_no_control_that_replaced_the_field() {
    for keys in TYPED {
        for mut app in Question::both() {
            app.typed(keys);
            assert_eq!(app.answer(), "none", "{keys:?}");
            // The person stops, reads the question and answers it.
            app.after_a_pause("1");
            assert_eq!(app.answer(), "yes", "{keys:?}");
        }
    }
    for mut app in Question::both() {
        app.typed("\x1b");
        assert_eq!(app.answer(), "no", "Escape answers at once");
    }
}

#[test]
fn a_click_into_the_field_and_a_reload_keep_the_pause() {
    let [mut app, _] = Question::both();
    app.after_a_pause("1");
    // The click and Enter come before the next frame.
    let (kind, col, row) = (MouseKind::Down, 0, 1);
    let click = MouseEvent { kind, col, row };
    app.host.handle_mouse(click).unwrap();
    assert_eq!(app.focused(), Some("prompt"));
    app.typed("\n");
    app.typed("3");
    assert_eq!(app.answer(), "yes");

    app.after_a_pause("1");
    app.typed("x");
    let asking = QUESTION.replace("asking = false\n  state", "asking = true\n  state");
    let plan = contract::compile_terminal(&asking).unwrap();
    app.host.reload_plan(plan, "/").unwrap();
    app.host.frame();
    assert_eq!(app.focused(), Some("first"));
    app.typed("\n");
    assert_eq!(app.answer(), "none");
}

#[test]
fn seeded_a_host_that_skips_the_pause_is_refused() {
    for keys in TYPED {
        let answers = Question::both().map(|mut app| {
            app.after_a_pause(keys);
            app.answer().to_owned()
        });
        // Enter alone has nothing to press, because the focus did not move.
        assert_eq!(
            answers.contains(&"none".to_owned()),
            keys == "\n",
            "{keys:?}"
        );
    }
}

#[test]
fn seeded_a_host_that_moves_the_focus_to_a_control_is_refused() {
    for mut app in Question::both() {
        app.typed("\t");
        app.after_a_pause("\n");
        assert_eq!(app.answer(), "yes");
    }
}

#[test]
fn tab_goes_on_from_the_place_of_a_lost_field() {
    for (tab, next) in [(Key::Named("Tab"), "yes"), (Key::BackTab, "no")] {
        for mut app in Question::both() {
            assert_eq!(app.focused(), None);
            app.key(tab.clone(), app.sent);
            assert_eq!(app.focused(), Some(next));
        }
    }
}

#[test]
fn a_field_that_works_again_takes_the_focus_back() {
    for by in ["1", "\t\n"] {
        let [mut app, _] = Question::both();
        app.after_a_pause(by);
        assert_eq!((app.answer(), app.focused()), ("yes", Some("prompt")));
        // Enter works there at once.
        app.typed("x\n");
        assert!(app.host.find_by_id("yes").is_some());
    }
}

#[test]
#[cfg(all(
    target_os = "macos",
    target_arch = "aarch64",
    not(feature = "kernel-override")
))]
fn unsplit_terminal_keeps_its_storage() {
    let plan = contract::compile_terminal("component App:\n  view:\n    text \"hello\"\n").unwrap();
    let host = Host::boot(plan, "/", (), (), Mode::Fullscreen, 40, 10).unwrap();
    // 24 bytes hold the map of Markdown texts, which the engine reads once.
    assert!(std::mem::size_of_val(host.companion()) <= 128);
    assert!(std::mem::size_of_val(&host) <= 7392);
}
