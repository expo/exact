//! A box that its `visibility` hides, now or at the end of a delay.
use super::*;

const PANEL: &str = r##"component App:
  state open = true
  state saved = 0
  action toggle:
    open = !open
  action save:
    saved = saved + 1
  view:
    column width=400 height=300:
      button "Toggle" testId="go" press=toggle height=40
      column(testId="panel", width="50%", height=100, visibility=(open ? "visible" : "hidden"), translate=(open ? "0 0" : "min(100px, 50%) 0"), transition=(open ? "translate 600ms linear" : "translate 600ms linear, visibility 0s 600ms")):
        button "Save" testId="save" press=save width="100%" height=60 padding=0 aria-keyshortcuts="Control+S"
        input aria-label="Name" value="" height=30
"##;

impl Stage {
    fn save(&self) -> Widget {
        fn find(w: &Widget) -> Option<Widget> {
            if w.is::<gtk4::Button>() {
                return Some(w.clone());
            }
            let children = std::iter::successors(w.first_child(), |w| w.next_sibling());
            children.into_iter().find_map(|child| find(&child))
        }
        find(&self.widget()).unwrap()
    }

    #[track_caller]
    fn panel(&self, shown: bool, [x, y]: [f64; 2]) {
        assert_eq!(self.widget().is_mapped(), shown, "drawn");
        assert_eq!(self.hits(x, y), shown, "pressed at {x}, {y}");
        assert_eq!(self.save().grab_focus(), shown, "focused");
        let read = !hidden_from_assistive_technology(&self.widget());
        assert_eq!(read, shown, "read");
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_closing_panel_stays_until_its_delay_ends() {
    let mut stage = Stage::open(PANEL, "panel", 2, true);
    stage.panel(true, [5., 45.]);
    stage.next();
    stage.wait();
    stage.at(10.);
    stage.panel(true, [5., 45.]);
    stage.at(10.599);
    stage.panel(true, [150., 45.]);
    assert!(stage.save().has_focus());
    stage.at(10.6);
    stage.panel(false, [150., 45.]);
    let focus = gtk4::prelude::GtkWindowExt::focus(&stage.state.window);
    assert!(focus.is_none_or(|w| !w.is_ancestor(&stage.widget())));
    assert_eq!(stage.player.step(10.61), None);
    // The list for an open panel names no `visibility`.
    stage.next();
    stage.wait();
    stage.at(20.);
    stage.panel(true, [150., 45.]);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_panel_that_opens_again_during_the_delay_never_hides() {
    let mut stage = Stage::open(PANEL, "panel", 2, true);
    stage.next();
    stage.wait();
    stage.at(10.);
    stage.at(10.3);
    stage.next();
    stage.wait();
    for now in [10.3, 10.6, 10.9, 12.] {
        stage.at(now);
        stage.panel(true, [150., 45.].map(|n| if now < 10.6 { n } else { 45. }));
    }
}

/// The panel is half as wide as the window, and half of it is less than 100 pixels at the end.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_resized_panel_keeps_its_delay() {
    let source = PANEL
        .replace(
            "column width=400 height=300",
            "column width=\"100%\" height=300",
        )
        .replace("translate 600ms linear", "translate 1ms");
    let host = boot(&source);
    let [go, panel] = ["go", "panel"].map(|id| target(&host, id));
    let actions = [
        Action::Presented(1),
        Action::Press(go),
        Action::Presented(2),
        Action::Size(200, 300),
        Action::End,
    ];
    let frames = replies_with::<true>(host, actions, Options::default());
    assert_eq!(frames.len(), 3);
    let mut stage = Stage::show(frames, panel, true);
    let left = |stage: &Stage| {
        let corner = stage
            .widget()
            .compute_point(&stage.state.fixed, &Point::zero());
        corner.unwrap().x()
    };
    stage.next();
    stage.wait();
    stage.at(10.);
    stage.at(10.3);
    assert_eq!(left(&stage), 100.);
    stage.next();
    stage.wait();
    stage.at(10.3);
    assert_eq!(left(&stage), 50.);
    stage.panel(true, [60., 45.]);
    stage.at(10.599);
    stage.panel(true, [60., 45.]);
    stage.at(10.6);
    stage.panel(false, [60., 45.]);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_keyframes_hide_the_box_at_their_end() {
    let source = PANEL
        .replace(
            "component App",
            "keyframes away:\n  from visibility=\"visible\"\n  to visibility=\"hidden\"\n\ncomponent App",
        )
        .replace(
            "visibility=(open ? \"visible\" : \"hidden\")",
            "animation=\"away 1s linear 2 forwards\"",
        );
    let stage = Stage::open(&source, "panel", 0, true);
    stage.at(10.);
    // Between the two values the box is visible.
    for (now, shown) in [(10.999, true), (11.5, true), (12., false)] {
        stage.at(now);
        stage.panel(shown, [5., 45.]);
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_animations_off_hide_the_panel_at_once() {
    let mut stage = Stage::open(PANEL, "panel", 1, true);
    stage
        .state
        .window
        .settings()
        .set_gtk_enable_animations(false);
    stage.next();
    stage.wait();
    stage.at(10.);
    let shown = stage.widget().is_mapped();
    stage
        .state
        .window
        .settings()
        .set_gtk_enable_animations(true);
    assert!(!shown);
}

/// The app still takes a press during the delay. A shortcut goes with the new style.
#[test]
fn a_closing_panel_takes_presses_and_gives_up_its_shortcut() {
    let mut host = boot(PANEL);
    let keys = |host: &Host<(), _>| host.commands(|key| Some(key.to_owned())).len();
    let [go, save] = ["go", "save"].map(|id| host.find(id).unwrap());
    assert_eq!(keys(&host), 1);
    host.press(go).unwrap();
    host.frame().unwrap();
    assert_eq!(keys(&host), 0);
    assert!(!host.inert(save));
}

/// A frame gives each widget its state again, also one that a transition has hidden.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_later_frame_keeps_the_panel_from_a_screen_reader() {
    let source = PANEL
        .replace(
            "      column(testId=\"panel\"",
            "      button (saved > 0 ? \"More\" : \"Add\") testId=\"more\" press=save height=20\n      column(testId=\"panel\"",
        )
        .replace("width=\"50%\"", "width=\"50%\", aria-hidden=(saved > 1)");
    let host = boot(&source);
    let [go, more, panel] = ["go", "more", "panel"].map(|id| target(&host, id));
    let presses = [go, more, more, go];
    let turns = (1..)
        .zip(presses)
        .flat_map(|(n, press)| [Action::Presented(n), Action::Press(press)]);
    let actions: Vec<_> = turns.chain([Action::End]).collect();
    let frames = replies_with::<true>(host, actions, Options::default());
    assert_eq!(frames.len(), presses.len() + 1);
    let mut stage = Stage::show(frames, panel, true);
    let read = |stage: &Stage| !hidden_from_assistive_technology(&stage.widget());
    stage.next();
    stage.at(10.);
    assert!(read(&stage));
    stage.at(10.6);
    assert!(!read(&stage));
    stage.next();
    assert!(!read(&stage) && !stage.save().grab_focus());
    // The panel opens again, and its own `aria-hidden` still hides it.
    stage.next();
    stage.next();
    stage.at(20.);
    assert!(stage.widget().is_mapped() && stage.save().grab_focus());
    assert!(!read(&stage));
}

/// A screen reader reads the label in a paragraph, and not the paragraph.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_hidden_paragraph_is_hidden_with_its_label() {
    let source = PANEL.replace(
        "      column(testId",
        "      text testId=\"note\" visibility=(open ? \"visible\" : \"hidden\"):\n        text \"Read \"\n        text \"this\" background-color=\"#ff0000\" padding-left=4\n      button (saved > 0 ? \"More\" : \"Add\") testId=\"more\" press=save height=20\n      column(testId",
    );
    let host = boot(&source);
    let [go, more, note] = ["go", "more", "note"].map(|id| target(&host, id));
    let actions = [
        Action::Presented(1),
        Action::Press(go),
        Action::Presented(2),
        Action::Press(more),
        Action::End,
    ];
    let frames = replies_with::<true>(host, actions, Options::default());
    assert_eq!(frames.len(), 3);
    let mut stage = Stage::show(frames, note, true);
    let label = inline::label(&stage.widget()).unwrap().clone().upcast();
    assert_ne!(stage.widget(), label);
    assert!(!hidden_from_assistive_technology(&label));
    for _ in 0..2 {
        stage.next();
        assert!(hidden_from_assistive_technology(&label));
    }
}

/// A screen reader reads the editor in a text area, and not the scroller around it.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_hidden_text_area_hides_its_editor() {
    let source = PANEL.replace(
        "      column(testId",
        "      textarea testId=\"note\" value=\"\" aria-label=\"Note\" height=40 aria-hidden=(saved == 1) visibility=(open ? \"visible\" : \"hidden\")\n      button (saved > 0 ? \"More\" : \"Add\") testId=\"more\" press=save height=20\n      column(testId",
    );
    let host = boot(&source);
    let [go, more, note] = ["go", "more", "note"].map(|id| target(&host, id));
    let presses = [go, more, go, more];
    let turns = (1..)
        .zip(presses)
        .flat_map(|(n, press)| [Action::Presented(n), Action::Press(press)]);
    let frames = replies_with::<true>(host, turns.chain([Action::End]), Options::default());
    assert_eq!(frames.len(), presses.len() + 1);
    let mut stage = Stage::show(frames, note, true);
    let editor = native::editor(&stage.widget()).unwrap().upcast();
    assert!(!hidden_from_assistive_technology(&editor));
    // The area opens again with an `aria-hidden` of its own, and then loses it.
    for (drawn, hidden) in [(false, true), (false, true), (true, true), (true, false)] {
        stage.next();
        assert_eq!(hidden_from_assistive_technology(&editor), hidden);
        assert_eq!(editor.grab_focus(), drawn);
    }
}

/// Hiding takes the focus away for its own time only.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_shown_element_takes_the_focus_as_it_did_before() {
    let hides = "testId=\"panel\" visibility=(open ? \"visible\" : \"hidden\")";
    let boxed = format!("column {hides} width=200 height=60:\n        text \"Plain\"");
    let paragraph = format!("text {hides}:\n        text \"Read \"\n        text \"this\" background-color=\"#ff0000\" padding-left=4");
    for (element, refuses) in [(&boxed, false), (&paragraph, false), (&boxed, true)] {
        let source = PANEL
            .split("      column(testId")
            .next()
            .unwrap()
            .to_owned()
            + "      "
            + element
            + "\n";
        let mut stage = Stage::open(&source, "panel", 2, true);
        let widget = stage.widget();
        if refuses {
            widget.set_can_focus(false);
        }
        let focus = || {
            (
                widget.can_focus(),
                widget.is_focusable(),
                widget.grab_focus(),
            )
        };
        let before = focus();
        assert_eq!(before, (!refuses, false, false), "{element}");
        stage.next();
        assert!(!widget.can_focus(), "{element}");
        stage.next();
        stage.wait();
        assert!(widget.is_mapped());
        assert_eq!(focus(), before, "{element}");
    }
}

/// `"unset"` leaves the button without a value of its own, and here without any motion.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_button_that_unsets_its_visibility_comes_back() {
    let source = r##"component App:
  state open = true
  action toggle:
    open = !open
  view:
    column width=400 height=300:
      button "Toggle" testId="go" press=toggle height=40
      button "Save" testId="panel" press=toggle width=200 height=60 visibility=(open ? "unset" : "hidden")
"##;
    let mut stage = Stage::open(source, "panel", 2, true);
    for shown in [false, true] {
        stage.next();
        stage.wait();
        stage.panel(shown, [5., 45.]);
    }
}

/// GTK takes the state away from a widget that it maps, also when the window comes back.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_aria_hidden_holds_from_the_first_frame() {
    for (element, moves) in [
        (r#"button "Save" press=toggle"#, false),
        (r#"button "Save" press=toggle"#, true),
        (r#"input value="" aria-label="Name""#, false),
        (r#"textarea value="" aria-label="Note""#, false),
        (r#"text "Plain""#, false),
    ] {
        let motion = if moves {
            " transition=\"opacity 1s\""
        } else {
            ""
        };
        let source = format!(
            "component App:\n  state open = true\n  action toggle:\n    open = !open\n  view:\n    column width=400 height=300:\n      {element} testId=\"panel\" aria-hidden=true width=200 height=60{motion}\n"
        );
        let stage = Stage::open(&source, "panel", 0, true);
        let widget = stage.widget();
        let read = native::spoken(&widget);
        assert!(widget.is_mapped());
        assert!(hidden_from_assistive_technology(&read), "{element}{motion}");
        stage.state.window.set_visible(false);
        stage.state.window.present();
        stage.wait();
        assert!(widget.is_mapped());
        assert!(hidden_from_assistive_technology(&read), "{element}{motion}");
    }
}

/// A list takes a row's widget again for a row that comes later.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_row_that_comes_after_a_hidden_one_is_read() {
    let source = r#"component App:
  state step = 0
  action go:
    step = step + 1
  view:
    column width=400 height=300:
      button "Go" testId="go" press=go height=40
      column aria-hidden=(step < 2):
        list virtualized=true height=200 estimated-item-height=40:
          for n in (step == 0 ? ["a", "b"] : step == 1 ? ["b"] : ["b", "c"]) key=n:
            text `Row ${n}` height=40
"#;
    let mut stage = Stage::open(source, "go", 2, true);
    let rows = |stage: &Stage| {
        let items = stage.state.widgets.iter();
        let items =
            items.filter(|(_, n)| n.widget.accessible_role() == gtk4::AccessibleRole::ListItem);
        items
            .map(|(target, n)| (*target, n.widget.clone()))
            .collect::<HashMap<_, _>>()
    };
    let first = rows(&stage);
    assert_eq!(first.len(), 2);
    assert!(first.values().all(hidden_from_assistive_technology));
    drop(first);
    stage.next();
    stage.wait();
    stage.next();
    stage.wait();
    let last = rows(&stage);
    assert_eq!(last.len(), 2);
    assert!(last.values().all(|row| row.is_mapped()));
    assert!(!last.values().any(hidden_from_assistive_technology));
}

/// The window opens with a dialog over the page.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_page_behind_a_first_dialog_is_hidden_until_it_closes() {
    let root = gtk4::Overlay::new();
    let page = gtk4::ScrolledWindow::new();
    root.set_child(Some(&page));
    let window = Window::builder().child(&root).build();
    let dialog = native::DialogSlot::new(&root);
    dialog.display(&page, true).unwrap();
    window.present();
    composition::wait_for_editor_frame(&window);
    assert!(page.is_mapped());
    assert!(hidden_from_assistive_technology(page.upcast_ref()));
    dialog.display(&page, false);
    window.set_visible(false);
    window.present();
    composition::wait_for_editor_frame(&window);
    assert!(!hidden_from_assistive_technology(page.upcast_ref()));
    window.destroy();
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_hidden_field_leaves_autofocus_to_the_next_one() {
    let field = |id: &str, hides: &str| {
        format!(
            "input testId=\"{id}\" value=\"\" aria-label=\"{id}\" autofocus=true height=30{hides}"
        )
    };
    let next = field("panel", "");
    let hidden = " visibility=\"hidden\"";
    for before in [
        field("first", hidden),
        format!("column{hidden}:\n        {}", field("first", "")),
        // The window places this one before the box that hides it.
        format!(
            "column{hidden}:\n        {}",
            field("first", " position=\"fixed\" z-index=-1")
        ),
    ] {
        let source = format!(
            "component App:\n  view:\n    column width=400 height=300:\n      button \"Go\" height=40\n      {before}\n      {next}\n"
        );
        let stage = Stage::open(&source, "panel", 0, true);
        let focus = gtk4::prelude::GtkWindowExt::focus(&stage.state.window);
        assert!(
            focus.is_some_and(|w| w == stage.widget() || w.is_ancestor(&stage.widget())),
            "{before}"
        );
    }
}

/// Two buttons with one shortcut, the first of them in a panel.
#[cfg(feature = "commands")]
struct Keyboard {
    stage: Stage,
    pressed: mpsc::Receiver<Action>,
    /// The first button and the second.
    buttons: [u32; 2],
}

#[cfg(feature = "commands")]
impl Keyboard {
    /// The window after a press on `press`. The menus are there from its second frame on.
    fn open(source: &str, press: Option<&str>) -> Self {
        let host = boot(source);
        let [panel, save, copy] = ["panel", "save", "copy"].map(|id| target(&host, id));
        let policy = || commands::Policy::read(&contract::compile(source).unwrap());
        let options = Options {
            commands: Some(policy()),
            ..Options::default()
        };
        let second = match press {
            Some(id) => Action::Press(target(&host, id)),
            None => Action::Size(400, 200),
        };
        let turns = [Action::Presented(1), second, Action::End];
        let frames = replies_with::<true>(host, turns, options);
        assert_eq!(frames.len(), 2);
        let mut stage = Stage::show(frames, panel, true);
        let (input, pressed) = mpsc::channel();
        let window = stage.state.window.clone();
        let root = window.child().and_downcast::<gtk4::Overlay>().unwrap();
        window.set_child(None::<&Widget>);
        let editors = stage.state.editors.clone();
        let menus = commands::Menus::attach(&window, &root, policy(), editors, input, None);
        stage.state.commands = Some(menus);
        stage.next();
        stage.wait();
        Self {
            stage,
            pressed,
            buttons: [save.node, copy.node],
        }
    }

    /// Which button answers the key.
    fn strike(&self) -> Option<usize> {
        let controllers = self.stage.state.window.observe_controllers();
        for at in 0..controllers.n_items() {
            let keys = controllers
                .item(at)
                .and_downcast::<gtk4::EventControllerKey>();
            if let Some(keys) = keys {
                let (key, held) = (u32::from('s'), gdk::ModifierType::CONTROL_MASK);
                keys.emit_by_name::<bool>("key-pressed", &[&key, &0_u32, &held]);
            }
        }
        match self.pressed.try_recv() {
            Ok(Action::Command(target, _)) => self.buttons.iter().position(|b| *b == target.node),
            _ => None,
        }
    }
}

/// The styles show the first button at once, and its transition only later.
#[cfg(feature = "commands")]
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_button_that_a_transition_still_hides_leaves_its_shortcut_to_the_next() {
    let source = PANEL
        .replace("open = true", "open = false")
        .replace(
            "(open ? \"translate 600ms linear\" : \"translate 600ms linear, visibility 0s 600ms\")",
            "\"visibility 0s 300ms\"",
        )
        + "      button \"Copy\" testId=\"copy\" press=save aria-keyshortcuts=\"Control+S\" height=40\n";
    let keyboard = Keyboard::open(&source, Some("go"));
    for (now, answers) in [(10., 1), (10.299, 1), (10.3, 0)] {
        keyboard.stage.at(now);
        assert_eq!(keyboard.strike(), Some(answers), "{now}");
    }
}

#[cfg(feature = "commands")]
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_button_that_keyframes_hide_leaves_its_shortcut_to_the_next() {
    let source = r##"keyframes away:
  from visibility="visible"
  to visibility="hidden"

component App:
  state saved = 0
  action save:
    saved = saved + 1
  view:
    column width=400 height=300:
      column testId="panel" animation="away 1s linear forwards":
        button "Save" testId="save" press=save aria-keyshortcuts="Control+S" height=40
      button "Copy" testId="copy" press=save aria-keyshortcuts="Control+S" height=40
"##;
    let keyboard = Keyboard::open(source, None);
    for (now, answers) in [(10., 0), (11., 1)] {
        keyboard.stage.at(now);
        assert_eq!(keyboard.strike(), Some(answers), "{now}");
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_dialog_gives_its_focus_past_a_hidden_control() {
    for hidden in [
        r#"button "Hidden" commandfor="ask" command="close" visibility="hidden" height=40"#,
        // The window places this one before the box that hides it.
        r#"column visibility="hidden":
          button "Hidden" commandfor="ask" command="close" position="fixed" z-index=-1 height=40"#,
    ] {
        gives_its_focus_past(hidden);
    }
}

fn gives_its_focus_past(hidden: &str) {
    let source = r##"component App:
  action ask:
    showModal("ask")
  view:
    column width=400 height=300:
      button "Ask" testId="go" press=ask height=40
      dialog id="ask" aria-label="Ask" width=200:
        HIDDEN
        button "Close" testId="close" commandfor="ask" command="close" height=40
"##
    .replace("HIDDEN", hidden);
    let host = boot(&source);
    let go = target(&host, "go");
    let close = host.find("close").unwrap();
    let actions = [Action::Presented(1), Action::Press(go), Action::End];
    let frames = replies_with::<true>(host, actions, Options::default());
    assert_eq!(frames.len(), 2);
    let mut stage = Stage::show(frames, go, true);
    stage.next();
    let focus = gtk4::prelude::GtkWindowExt::focus(&stage.state.window);
    let mut widgets = stage.state.widgets.iter();
    let (_, shown) = widgets.find(|(target, _)| target.node == close).unwrap();
    assert_eq!(focus.as_ref(), Some(&shown.widget), "{hidden}");
}

/// A panel that hides with one button in it that stays, and one that leaves later.
const NEST: &str = r##"component App:
  state open = true
  action toggle:
    open = !open
  view:
    column width=400 height=300:
      button "Toggle" testId="go" press=toggle height=40
      column testId="panel" role="group" aria-label="Panel" width=300 height=200 background-color="#ff0000" visibility=(open ? "visible" : "hidden"):
        button "Plain" testId="plain" press=toggle width=100 height=40
        row testId="middle" background-color="#0000ff" height=40 gap=0:
          button "Stays" testId="stays" press=toggle visibility="visible" width=100 height=40
          text "Beside" testId="beside" width=100 height=40
        button "Slow" testId="slow" press=toggle width=100 height=40 transition="visibility 0s 300ms"
"##;

/// The window of a source, with what each named element shows at the moment.
struct Nest(Stage, HashMap<&'static str, Target>);

impl Nest {
    fn open(source: &str, ids: &[&'static str], presses: usize) -> Self {
        let host = boot(source);
        let targets: HashMap<_, _> = ids.iter().map(|&id| (id, target(&host, id))).collect();
        let go = targets["go"];
        let turns = (1..).flat_map(|n| [Action::Presented(n), Action::Press(go)]);
        let actions = turns.take(presses * 2).chain([Action::End]);
        let catalogue = vector::tests::catalogue(&contract::compile(source).unwrap());
        let frames = worker_frames(Options::default(), actions, |channels| {
            drive::<true, _>(
                host,
                Interactions::default(),
                catalogue,
                api::Images::default(),
                16.,
                Instant::now(),
                channels,
                #[cfg(feature = "signed-live")]
                None,
            )
        });
        let frames = frames.unwrap();
        assert_eq!(frames.len(), presses + 1);
        Self(Stage::show(frames, go, true), targets)
    }

    fn widget(&self, id: &str) -> Widget {
        self.0.state.widgets[&self.1[id]].widget.clone()
    }

    /// What a press in the middle of an element reaches.
    fn pressed(&self, id: &str) -> Option<Widget> {
        // A menu lies over the page.
        let (widget, page) = (self.widget(id), self.0.state.window.child().unwrap());
        let middle = Point::new(widget.width() as f32 / 2., widget.height() as f32 / 2.);
        let at = widget.compute_point(&page, &middle).unwrap();
        page.pick(at.x().into(), at.y().into(), PickFlags::DEFAULT)
    }

    /// Each element is drawn, takes a press and is read, or none of the three.
    #[track_caller]
    fn expect(&self, shown: &[&str], hidden: &[&str]) {
        for (ids, shows) in [(shown, true), (hidden, false)] {
            for &id in ids {
                let widget = self.widget(id);
                let hit = self.pressed(id);
                let hit = hit.is_some_and(|w| w == widget || w.is_ancestor(&widget));
                let mut around = std::iter::successors(Some(widget.clone()), |w| w.parent());
                let read = !around.any(|w| hidden_from_assistive_technology(&native::spoken(&w)));
                let seen = [widget.is_mapped(), hit, read];
                assert_eq!(seen, [shows; 3], "{id}: drawn, pressed, read");
                if widget.is::<gtk4::Button>() {
                    assert_eq!(widget.grab_focus(), shows, "{id}: focused");
                }
            }
        }
    }

    /// Whether a box draws its own fill and has its own name.
    #[allow(deprecated)]
    fn own(&self, id: &str) -> [bool; 2] {
        let w = self.widget(id);
        let snapshot = gtk4::Snapshot::new();
        let (wide, high) = (w.width().into(), w.height().into());
        snapshot.render_background(&w.style_context(), 0., 0., wide, high);
        let named = !super::semantics::label_matches(&w, c"");
        [snapshot.to_node().is_some(), named]
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_visible_element_stays_when_the_box_around_it_hides() {
    let ids = ["go", "panel", "plain", "middle", "stays", "beside", "slow"];
    let mut nest = Nest::open(NEST, &ids, 3);
    nest.expect(&["panel", "plain", "stays", "beside", "slow"], &[]);
    assert_eq!(nest.own("panel"), [true, true]);
    assert!(nest.widget("stays").grab_focus());
    for turn in 0..2 {
        nest.0.next();
        nest.0.wait();
        assert!(nest.widget("stays").has_focus(), "{turn}");
        nest.0.at(10. + f64::from(turn));
        nest.0.at(10.5 + f64::from(turn));
        if turn == 0 {
            nest.expect(&["stays"], &["plain", "beside", "slow"]);
            // The boxes around it keep its place and show nothing themselves.
            assert_eq!([nest.own("panel"), nest.own("middle")], [[false; 2]; 2]);
            let page = nest.0.state.fixed.clone();
            for id in ["plain", "beside", "slow"] {
                let hit = nest.pressed(id);
                assert!(hit.is_none_or(|w| !w.is_ancestor(&page)), "{id}");
            }
            assert!(nest.widget("stays").grab_focus());
        }
    }
    nest.expect(&["panel", "plain", "stays", "beside", "slow"], &[]);
    assert_eq!(nest.own("panel"), [true, true]);
    assert!(nest.own("middle")[0]);
}

/// `"unset"` leaves the box without any motion. The frame that says so gives it its name and focus.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_box_that_comes_back_takes_the_name_of_its_frame() {
    let source = NEST
        .replace(
            "(open ? \"visible\" : \"hidden\")",
            "(open ? \"unset\" : \"hidden\")",
        )
        .replace(
            "aria-label=\"Panel\"",
            "aria-label=(open ? \"Panel\" : \"Away\") tabindex=(open ? -1 : 0)",
        );
    let mut nest = Nest::open(&source, &["go", "panel", "stays"], 2);
    nest.0.next();
    nest.0.wait();
    assert_eq!(nest.own("panel"), [false; 2]);
    nest.0.next();
    nest.0.wait();
    let panel = nest.widget("panel");
    assert!(super::semantics::label_matches(&panel, c"Panel"));
    assert!(!panel.is_focusable());
}

/// A box with a gesture has no motion of its own, and empties like any other box.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_visible_element_stays_in_a_hidden_box_with_a_gesture() {
    let source = NEST.replace(
        "testId=\"panel\"",
        "testId=\"panel\" gesture=\"swipe(both, knee=40)\" swipeleft=toggle swiperight=toggle",
    );
    let mut nest = Nest::open(&source, &["go", "panel", "plain", "stays"], 1);
    nest.0.next();
    nest.0.wait();
    nest.expect(&["stays"], &["plain"]);
    assert_eq!(nest.own("panel"), [false; 2]);
}

/// A browser starts the transition of the child when its parent hides.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_child_hides_after_its_own_delay() {
    for (delay, hides) in [("", 0.), (" transition=\"visibility 0s 200ms\"", 0.2)] {
        let source = NEST.replace(
            "background-color=\"#ff0000\"",
            &format!("background-color=\"#ff0000\"{delay}"),
        );
        let mut nest = Nest::open(&source, &["go", "plain", "stays", "slow"], 2);
        nest.0.next();
        nest.0.wait();
        nest.0.at(10.);
        if hides > 0. {
            nest.0.at(10.199);
            nest.expect(&["plain", "slow", "stays"], &[]);
        }
        nest.0.at(10. + hides);
        nest.expect(&["slow", "stays"], &["plain"]);
        nest.0.at(10.299 + hides);
        nest.expect(&["slow", "stays"], &["plain"]);
        nest.0.at(10.301 + hides);
        nest.expect(&["stays"], &["plain", "slow"]);
        assert_eq!(nest.0.player.step(11.), None);
    }
}

/// An element plays no transition when it comes. This one is placed before its parent.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_fixed_child_of_a_hidden_box_never_shows() {
    let source = NEST.replace("open = true", "open = false").replace(
        "testId=\"slow\"",
        "testId=\"slow\" position=\"fixed\" top=200 left=300 z-index=-1",
    );
    let mut nest = Nest::open(&source, &["go", "slow"], 1);
    nest.expect(&[], &["slow"]);
    // It shows after its own delay.
    nest.0.next();
    nest.0.wait();
    nest.0.at(10.);
    nest.expect(&[], &["slow"]);
    nest.0.at(10.301);
    nest.expect(&["slow"], &[]);
}

/// A button goes with all of its content, also with a child whose transition is longer.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_hidden_scroller_takes_its_slow_child_along() {
    let source = NEST.replace(
        "column testId=\"panel\" role=\"group\"",
        "scroll testId=\"panel\" role=\"group\"",
    );
    let source = source.replace(" visibility=\"visible\"", "");
    let mut nest = Nest::open(&source, &["go", "panel", "plain", "slow"], 2);
    nest.0.next();
    nest.0.wait();
    nest.0.at(10.);
    nest.expect(&[], &["panel", "plain", "slow"]);
    nest.0.next();
    nest.0.wait();
    nest.0.at(20.);
    nest.expect(&["plain", "slow"], &[]);
}

/// The window puts a fixed box elsewhere. It still inherits from the element around it.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_fixed_box_hides_with_the_element_around_it() {
    let plain = ["width=100 height=40", "", ""];
    for [panel, between, pinned] in [
        plain,
        // The box between them plays something else.
        [plain[0], "transition=\"opacity 300ms\"", ""],
        // The window places the fixed box first.
        [plain[0], "", "z-index=-1"],
        ["width=0 height=0 overflow=\"hidden\"", "", ""],
    ] {
        let source = format!(
            r##"component App:
  state open = true
  action toggle:
    open = !open
  view:
    column width=400 height=300:
      button "Toggle" testId="go" press=toggle height=40
      column {panel} visibility=(open ? "visible" : "hidden"):
        column testId="between" {between}:
          button "Pinned" testId="pinned" press=toggle position="fixed" top=200 left=200 width=100 height=40 {pinned}
"##
        );
        println!("{panel} {between} {pinned}");
        let mut nest = Nest::open(&source, &["go", "pinned"], 2);
        nest.expect(&["pinned"], &[]);
        nest.0.next();
        nest.0.wait();
        nest.expect(&[], &["pinned"]);
        nest.0.next();
        nest.0.wait();
        nest.expect(&["pinned"], &[]);
    }
}

/// A grouped row draws the line below it over its content, and not in its style.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_hidden_row_takes_its_line_along() {
    let source = r##"component App:
  state open = true
  action toggle:
    open = !open
  view:
    column width=400 height=300:
      button "Toggle" testId="go" press=toggle height=40
      list listStyle="inset-grouped" width=400 height=200:
        section:
          row testId="row" height=40 visibility=(open ? "visible" : "hidden"):
            button "Stays" testId="stays" press=toggle visibility="visible" width=100 height=30
          row height=40:
            text "Below"
"##;
    let mut nest = Nest::open(source, &["go", "row", "stays"], 2);
    for shown in [true, false, true] {
        nest.expect(&["stays"], &[]);
        let row = nest.widget("row");
        let [x, foot] = [row.width() - 20, row.height() - 1];
        let at = |y: i32| {
            let page = nest.0.state.window.child().unwrap();
            let place = row.compute_point(&page, &Point::new(x as f32, y as f32));
            let place = place.unwrap();
            opacity::shot(&nest.0.state)(place.x() as usize, place.y() as usize)
        };
        assert_eq!(at(foot) != at(foot - 10), shown, "line");
        if nest.0.frames.len() > 0 {
            nest.0.next();
            nest.0.wait();
        }
    }
}

/// A command follows the `visibility` of its own button, and not that of the box around it.
#[test]
fn a_visible_button_in_a_hidden_box_keeps_its_shortcut() {
    let source = NEST
        .replace(
            "press=toggle width=100",
            "press=toggle aria-keyshortcuts=\"Control+P\" width=100",
        )
        .replace(
            "visibility=\"visible\" width=100",
            "visibility=\"visible\" aria-keyshortcuts=\"Control+S\" width=100",
        );
    let mut host = boot(&source);
    let keys = |host: &Host<(), _>| -> Vec<_> {
        let all = host.commands(|key| Some(key.to_owned()));
        all.into_iter().flat_map(|c| c.keys).collect()
    };
    assert_eq!(keys(&host), ["Control+P", "Control+S"]);
    host.press(host.find("go").unwrap()).unwrap();
    host.frame().unwrap();
    assert_eq!(keys(&host), ["Control+S"]);
}

/// The window moves these elements itself, and their `visibility` hides them all the same.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_element_that_the_window_moves_hides() {
    let kinds = [
        r#"
      scroll height=100 width=200:
        button "Top" testId="it" press=toggle position="sticky" top=0 width=200 height=40 LOOK
        text "Tall" height=300
"#,
        r##"
      list id="rows" virtualized=true reorderdrop=move height=100 width=200 estimated-item-height=44:
        for n in rows key=n:
          row testId="it" height=44 background-color="#00ff00" LOOK:
            box reorderFor="rows" width=44 height=44 touch-action="none" aria-label="Move"
            text n
"##,
        r##"
      svg testId="it" aria-label="Square" width=40 height=40 viewBox="0 0 20 20" LOOK:
        rect width=20 height=20 fill="#ff0000"
"##,
        r##"
      column testId="it" width=200 height=60 background-color="#00ff00" gesture="swipe(both, knee=40)" swipeleft=act swiperight=act LOOK:
        text "Swipe"
"##,
    ];
    for view in kinds {
        let source = format!(
            r#"component App:
  state open = true
  state rows = ["a"]
  action toggle:
    open = !open
  action act:
    open = true
  action move(key: string, before: string?):
    open = true
  view:
    column width=400 height=300:
      button "Toggle" testId="go" press=toggle height=40
{}"#,
            &view[1..].replace("LOOK", "visibility=(open ? \"visible\" : \"hidden\")")
        );
        let root = tempfile::tempdir().unwrap();
        api::describe(root.path(), &contract::compile(&source).unwrap(), false).unwrap();
        let mut nest = Nest::open(&source, &["go", "it"], 2);
        for shown in [true, false, true] {
            let (it, none): (&[&str], &[&str]) = (&["it"], &[]);
            let (shows, hides) = if shown { (it, none) } else { (none, it) };
            nest.expect(shows, hides);
            if nest.0.frames.len() > 0 {
                nest.0.next();
                nest.0.wait();
            }
        }
    }
}

/// A page with a button that opens a dialog, and both frames. `around` goes before the dialog.
fn dialog(around: &str, content: &str) -> (Stage, impl Fn(&Stage, &str) -> Widget) {
    let depth = if around.is_empty() { 6 } else { 8 };
    let content = content
        .lines()
        .map(|line| format!("{:depth$}  {line}\n", ""))
        .collect::<String>();
    let source = format!(
        "component App:\n  action ask:\n    showModal(\"ask\")\n  view:\n    column width=400 height=300:\n      button \"Ask\" testId=\"go\" press=ask height=40\n{around}{:depth$}dialog id=\"ask\" aria-label=\"Ask\" width=200:\n{content}",
        ""
    );
    let host = boot(&source);
    let go = target(&host, "go");
    let nodes: HashMap<_, _> = ["want", "other"]
        .into_iter()
        .filter_map(|id| Some((id, host.find(id)?)))
        .collect();
    let actions = [Action::Presented(1), Action::Press(go), Action::End];
    let frames = replies_with::<true>(host, actions, Options::default());
    assert_eq!(frames.len(), 2);
    let mut stage = Stage::show(frames, go, true);
    assert!(stage.widget().grab_focus());
    stage.next();
    stage.wait();
    let find = move |stage: &Stage, id: &str| {
        let mut widgets = stage.state.widgets.iter();
        let (_, shown) = widgets.find(|(t, _)| t.node == nodes[id]).unwrap();
        shown.widget.clone()
    };
    (stage, find)
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_dialog_gives_its_first_focus_to_the_control_that_a_browser_picks() {
    let input = |id: &str, more: &str| {
        format!("input testId=\"{id}\" value=\"ab\" aria-label=\"{id}\" height=30{more}\n")
    };
    let link = |id: &str, more: &str| {
        format!("text \"[Read](https://example.test)\" markup=\"markdown\" testId=\"{id}\" height=30{more}\n")
    };
    let button = |id: &str, more: &str| format!("button \"Go\" testId=\"{id}\" height=30{more}\n");
    let select = |id: &str, more: &str| {
        format!("select testId=\"{id}\" value=\"a\" aria-label=\"{id}\" height=30{more}:\n  option \"A\" value=\"a\"\n")
    };
    let control = |kind: &str| {
        let own = format!("input type=\"{kind}\" testId=\"want\" aria-label=\"want\" height=30\n");
        own + &button("other", "")
    };
    let (hidden, auto) = (" visibility=\"hidden\"", " autofocus=true");
    let area = "textarea testId=\"want\" value=\"\" aria-label=\"Note\" height=40\n";
    let mut wrong = Vec::new();
    for content in [
        input("want", ""),
        area.into(),
        input("want", "") + &button("other", ""),
        button("want", "") + &input("other", ""),
        input("other", hidden) + &input("want", ""),
        button("other", "") + &input("want", auto),
        button("other", " tabindex=-1") + &button("want", ""),
        button("other", "") + &button("want", " tabindex=-1 autofocus=true"),
        input("other", &format!("{auto}{hidden}")) + &button("x", "") + &input("want", auto),
        format!("column{hidden}:\n  {}", input("other", auto))
            + &button("x", "")
            + &input("want", auto),
        input("other", " disabled=true") + &input("want", ""),
        link("want", ""),
        link("other", hidden) + &link("want", ""),
        link("want", "") + &button("other", ""),
        "column testId=\"other\" height=60 overflow-y=\"auto\":\n  button \"Go\" testId=\"want\" height=90\n".into(),
        select("want", ""),
        select("want", "") + &button("other", ""),
        button("other", "") + &select("want", auto),
        select("other", " disabled=true") + &button("want", ""),
        select("other", hidden) + &button("want", ""),
        control("checkbox"),
        control("checkbox\" role=\"switch"),
        control("range"),
        control("date"),
        control("time"),
        control("color"),
        control("file"),
        // The dialog itself takes the focus.
        "text \"Plain\"\n".into(),
        link("other", hidden),
        input("other", hidden),
        format!("column{hidden}:\n  {}", button("other", "")),
        button("other", " tabindex=-1"),
    ] {
        let (stage, find) = dialog("", &content);
        let focus = gtk4::prelude::GtkWindowExt::focus(&stage.state.window);
        let card = stage.state.card.popup().ancestor(gtk4::Frame::static_type());
        let right = match (&focus, content.contains("\"want\"")) {
            (Some(w), true) => {
                let want = find(&stage, "want");
                *w == want || w.is_ancestor(&want)
            }
            (focus, _) => *focus == card,
        };
        if !right {
            wrong.push(format!("{content}{focus:?}"));
        }
        stage.state.window.destroy();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// A browser shows a modal dialog in the top layer, also from inside a hidden box.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_dialog_in_a_hidden_box_shows_and_takes_the_focus() {
    let around = "      column visibility=\"hidden\":\n";
    let (stage, find) = dialog(around, "button \"Go\" testId=\"want\" height=30");
    let want = find(&stage, "want");
    assert!(want.is_mapped() && want.has_focus());
}

/// The menu lies over the page, and still belongs to the box that hides it.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_menu_hides_with_the_box_around_it() {
    let source = |hides: &str| {
        format!(
            r##"keyframes away:
  from visibility="visible"
  to visibility="hidden"

component App:
  view:
    column width=400 height=300:
      button "Menu" testId="go" popovertarget="menu" height=40
      column testId="panel" {hides}:
        column position="relative":
          column id="menu" popover="auto" role="menu" position="absolute":
            button "One" role="menuitem" testId="one"
"##
        )
    };
    let open = |hides: &str| {
        let mut host = boot(&source(hides));
        host.frame().unwrap();
        host.press(host.find("go").unwrap()).unwrap();
        let [panel, one] = ["panel", "one"].map(|id| target(&host, id));
        let frames = replies_with::<true>(host, [Action::End], Options::default());
        let stage = Stage::show(frames, panel, true);
        let one = stage.state.widgets[&one].widget.clone();
        (stage, one)
    };
    let (stage, one) = open("visibility=\"hidden\"");
    assert!(!one.is_mapped() && !one.has_focus() && !one.grab_focus());
    stage.state.window.destroy();

    let (stage, one) = open("animation=\"away 1s linear forwards\"");
    stage.at(10.);
    assert!(one.is_mapped() && one.has_focus());
    stage.at(11.);
    assert!(!one.is_mapped() && !one.has_focus() && !one.grab_focus());
}

#[test]
fn a_dialog_in_a_hidden_box_answers_its_shortcuts() {
    let source = r##"component App:
  action ask:
    showModal("ask")
  view:
    column width=400 height=300:
      button "Ask" testId="go" press=ask height=40
      column visibility="hidden":
        dialog id="ask" aria-label="Ask" width=200:
          button "Save" press=ask aria-keyshortcuts="Control+S" height=40
"##;
    let mut host = boot(source);
    let keys = |host: &Host<(), _>| host.commands(|key| Some(key.to_owned())).len();
    assert_eq!(keys(&host), 0);
    host.press(host.find("go").unwrap()).unwrap();
    host.frame().unwrap();
    assert_eq!(keys(&host), 1);
}

/// A menu with a `visibility` of its own. The last item toggles it.
const MENU: &str = r##"keyframes late:
  from visibility="hidden"
  to visibility="hidden"

component App:
  state open = true
  action toggle:
    open = !open
  view:
    column width=400 height=300:
      button "Menu" testId="go" popovertarget="menu" height=40
      column testId="around" position="relative" AROUND:
        column id="menu" testId="menu" popover="auto" role="menu" aria-label="Edit" position="absolute" width=200 background-color="#ff0000" LOOK:
          button "Copy" testId="copy" role="menuitem" press=toggle height=40
          button "More" testId="more" role="menuitem" press=toggle height=40 MORE
"##;
const SWITCHED: &str = "visibility=(open ? \"visible\" : \"hidden\")";

/// The window with the menu open, and a frame for each press of its last item.
fn menu(source: &str, presses: usize) -> Nest {
    menu_by(source, "more", presses)
}

fn menu_by(source: &str, presser: &'static str, presses: usize) -> Nest {
    let mut host = boot(source);
    host.frame().unwrap();
    host.press(host.find("go").unwrap()).unwrap();
    let ids = ["go", "menu", "copy", "more", presser];
    let targets: HashMap<_, _> = ids.iter().map(|&id| (id, target(&host, id))).collect();
    let (go, presser) = (targets["go"], targets[presser]);
    let turns = (1..).flat_map(|n| [Action::Presented(n), Action::Press(presser)]);
    let actions = turns.take(presses * 2).chain([Action::End]);
    let frames = replies_with::<true>(host, actions, Options::default());
    assert_eq!(frames.len(), presses + 1);
    Nest(Stage::show(frames, go, true), targets)
}

fn menu_source(around: &str, look: &str, more: &str) -> String {
    let source = MENU.replace("AROUND", around).replace("LOOK", look);
    source.replace("MORE", more)
}

/// A hidden menu stays open. The page under it takes the presses, as in a browser.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_menu_hides_by_its_own_visibility() {
    for (delay, hides) in [("", 0.), (" transition=\"visibility 0s 300ms\"", 0.3)] {
        let look = format!("{SWITCHED}{delay}");
        let mut nest = menu(&menu_source("", &look, ""), 2);
        let all = ["menu", "copy", "more"];
        nest.expect(&all, &[]);
        assert!(nest.widget("copy").grab_focus());
        nest.0.next();
        nest.0.wait();
        nest.0.at(10.);
        if hides > 0. {
            nest.0.at(10.299);
            nest.expect(&all, &[]);
        }
        nest.0.at(10.001 + hides);
        nest.expect(&[], &all);
        let focus = gtk4::prelude::GtkWindowExt::focus(&nest.0.state.window);
        assert!(focus.is_none_or(|w| !w.is_ancestor(&nest.widget("menu"))));
        nest.0.next();
        nest.0.wait();
        nest.0.at(20.);
        nest.0.at(20.301);
        nest.expect(&all, &[]);
        nest.0.state.window.destroy();
    }
}

/// These keyframes hide the menu for the first 600 ms after it opens.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_menu_shows_after_the_delay_of_its_keyframes() {
    let nest = menu(&menu_source("", "animation=\"late 600ms\"", ""), 0);
    let all = ["menu", "copy", "more"];
    nest.0.at(10.);
    nest.expect(&[], &all);
    nest.0.at(10.599);
    nest.expect(&[], &all);
    nest.0.at(10.601);
    nest.expect(&all, &[]);
}

/// The keyframes of the menu and the box around it can both hide it. It comes back, with the focus,
/// when neither does.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_menu_with_keyframes_in_a_hidden_box_takes_the_focus_again() {
    let all = ["menu", "copy", "more"];
    for (look, both) in [("late 600ms", 10.3), ("late 600ms 600ms", 10.9)] {
        let source = menu_source(SWITCHED, &format!("animation=\"{look}\""), "");
        let source = source.replace("open = true", "open = false");
        // A button on the page takes the press while the menu is hidden.
        let source = source + "      button \"Switch\" testId=\"switch\" press=toggle height=40\n";
        let mut nest = menu_by(&source, "switch", 1);
        nest.0.at(10.);
        nest.expect(&[], &all);
        nest.0.at(both);
        nest.expect(&[], &all);
        nest.0.next();
        nest.0.wait();
        nest.0.at(both + 0.01);
        nest.expect(&[], &all);
        nest.0.at(both + 1.);
        nest.expect(&all, &[]);
        assert!(nest.widget("copy").grab_focus(), "{look}");
        nest.0.state.window.destroy();
    }
}

/// The menu empties around an item that stays, whether it hides itself or the box around it does.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_visible_item_stays_in_a_hidden_menu() {
    for (around, look) in [("", SWITCHED), (SWITCHED, "")] {
        let source = menu_source(around, look, "visibility=\"visible\"");
        let mut nest = menu(&source, 2);
        for shown in [true, false, true] {
            let (shows, hides): (&[&str], &[&str]) = match shown {
                true => (&["menu", "copy", "more"], &[]),
                false => (&["more"], &["copy"]),
            };
            nest.expect(shows, hides);
            assert_eq!(nest.own("menu"), [shown; 2], "{around}{look}");
            if nest.0.frames.len() > 0 {
                nest.0.next();
                nest.0.wait();
            }
        }
        nest.0.state.window.destroy();
    }
}

/// The keys and the first focus of a menu go past an item that is hidden, as in a browser.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_menu_keys_pass_a_hidden_item() {
    use gdk::Key as K;
    let source = menu_source("", SWITCHED, "visibility=\"visible\"");
    let source = source.replace("open = true", "open = false");
    let mut nest = menu(&source, 1);
    let press = |nest: &Nest, key: K| {
        let controllers = nest.0.state.window.observe_controllers();
        for keys in controllers.iter::<glib::Object>().flatten() {
            if let Ok(keys) = keys.downcast::<gtk4::EventControllerKey>() {
                let none = gdk::ModifierType::empty();
                keys.emit_by_name::<bool>("key-pressed", &[&key, &0_u32, &none]);
            }
        }
    };
    assert!(nest.widget("more").has_focus());
    for key in [K::Down, K::Up, K::Home, K::End] {
        assert!(nest.widget("go").grab_focus());
        press(&nest, key);
        assert!(nest.widget("more").has_focus(), "{key:?}");
    }
    nest.0.next();
    nest.0.wait();
    press(&nest, K::Down);
    assert!(nest.widget("copy").has_focus());
}

/// What the check names instead of `visibility` for a shape and for text in a paragraph.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn hidden_shape_and_word_draw_nothing_the_other_way() {
    for (view, at) in [
        (
            r##"svg testId="it" width=40 height=40 viewBox="0 0 40 40":
        rect width=40 height=40 fill=(open ? "#ff0000" : "none")
"##,
            [20., 20.],
        ),
        (
            r##"text testId="it" font-size=40:
        text "a"
        text "██" color=(open ? "#ff0000" : "transparent")
"##,
            [45., 30.],
        ),
    ] {
        // A shape or a word that falls back to the color around it is green.
        let source = format!(
            r##"component App:
  state open = true
  action toggle:
    open = !open
  view:
    column width=400 height=300 color="#00ff00":
      button "Toggle" testId="go" press=toggle height=40
      {view}"##
        );
        let mut nest = Nest::open(&source, &["go", "it"], 1);
        for color in [[255, 0, 0], [0; 3]] {
            let (widget, page) = (nest.widget("it"), nest.0.state.window.child().unwrap());
            let place = widget.compute_point(&page, &Point::new(at[0], at[1]));
            let place = place.unwrap();
            let shown = opacity::shot(&nest.0.state)(place.x() as usize, place.y() as usize);
            assert_eq!(shown, color, "{view}");
            if nest.0.frames.len() > 0 {
                nest.0.next();
                nest.0.wait();
            }
        }
        nest.0.state.window.destroy();
    }
}
