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
