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
