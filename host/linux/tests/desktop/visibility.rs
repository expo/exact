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

#[cfg(feature = "commands")]
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_button_that_keyframes_hide_gives_up_its_shortcut() {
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
"##;
    let host = boot(source);
    let [panel, save] = ["panel", "save"].map(|id| target(&host, id));
    let policy = || commands::Policy::read(&contract::compile(source).unwrap());
    let options = Options {
        commands: Some(policy()),
        ..Options::default()
    };
    let turns = [Action::Presented(1), Action::Size(400, 200), Action::End];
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
    let strike = || {
        let controllers = window.observe_controllers();
        for at in 0..controllers.n_items() {
            let keys = controllers
                .item(at)
                .and_downcast::<gtk4::EventControllerKey>();
            if let Some(keys) = keys {
                let (key, held) = (u32::from('s'), gdk::ModifierType::CONTROL_MASK);
                keys.emit_by_name::<bool>("key-pressed", &[&key, &0_u32, &held]);
            }
        }
        match pressed.try_recv() {
            Ok(Action::Command(target, _)) => Some(target.node),
            _ => None,
        }
    };
    stage.at(10.);
    assert_eq!(strike(), Some(save.node));
    stage.at(11.);
    assert!(!stage.widget().is_mapped());
    assert_eq!(strike(), None);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_dialog_gives_its_focus_past_a_hidden_control() {
    let source = r##"component App:
  action ask:
    showModal("ask")
  view:
    column width=400 height=300:
      button "Ask" testId="go" press=ask height=40
      dialog id="ask" aria-label="Ask" width=200:
        button "Hidden" commandfor="ask" command="close" visibility="hidden" height=40
        button "Close" testId="close" commandfor="ask" command="close" height=40
"##;
    let host = boot(source);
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
    assert_eq!(focus.as_ref(), Some(&shown.widget));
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
