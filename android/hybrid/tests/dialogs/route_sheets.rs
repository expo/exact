//! A modal route with declared heights opens in the window of a dialog sheet.

use super::wire::{Mirror, COVERED, DIALOG_ROOT};
use exact_android::{FixedMeasure, Session};
use exact_engine_api::{SafeAreaInsets, Viewport};

const APP: &str = r##"
routes nav:
  home "/":
    filters "/filters" modal detents="large,50%":
      range "/range"
      help "/help" modal
    draft "/draft" modal detents="medium"

component App:
  state asked = 0
  action open(path: string):
    nav = push(nav, path)
  action ask:
    asked = asked + 1
  view:
    main navigationBack="back" width="100%" height="100%":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` testId=`page-${e.name}` position="absolute" inset=0:
          text `${e.name} ${asked}`
          button "Filters" press=open("/filters") testId=`${e.name}-filters`
          button "Range" press=open("/filters/range") testId=`${e.name}-range`
          button "Help" press=open("/filters/help") testId=`${e.name}-help`
          button "Draft" press=open("/draft") testId=`${e.name}-draft`
          if e.name == "draft":
            button "Keep" id="back" press=ask testId="keep"
"##;

struct App(Session, Mirror);

impl App {
    fn boot() -> Self {
        let plan = contract::compile(APP).unwrap().encode();
        let viewport = Viewport {
            width: 390.0,
            height: 844.0,
            font: 16.0,
        };
        let session = Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure);
        let mut app = App(session.unwrap(), Mirror::default());
        app.pump();
        app
    }

    fn pump(&mut self) {
        while let Some(delta) = self.0.take_and_acknowledge_delta() {
            self.1.apply(&delta);
        }
    }

    fn press(&mut self, id: &str) {
        let node = self.node(id);
        let generation = self.1.nodes[&node].generation;
        assert!(self.0.press(self.1.revision, node, generation, 1), "{id}");
        self.pump();
    }

    /// The pages in windows of their own, lowest first, with their group and heights.
    fn sheets(&self) -> Vec<(u32, u32, &str)> {
        let Some(tail) = &self.1.dialogs else {
            return Vec::new();
        };
        let row = |id: &u32| tail.dialogs.iter().find(|r| r.node == *id).unwrap();
        let rows = tail.open_stack.iter().map(row);
        rows.map(|r| (r.node, r.group, &*r.detents)).collect()
    }

    fn node(&self, id: &str) -> u32 {
        let [node] = self.1.any_by_test_id(id)[..] else {
            panic!("{id}");
        };
        node
    }

    fn page(&self, name: &str) -> u32 {
        self.node(&format!("page-{name}"))
    }

    /// Whether the main window paints the page, and whether another window does.
    fn placed(&self, name: &str) -> (bool, bool) {
        let flags = self.1.nodes[&self.page(name)].flags;
        let shown = flags & COVERED == 0;
        let own = flags & DIALOG_ROOT != 0;
        (shown && !own, shown && own)
    }

    fn leave(&mut self, whole: bool) -> bool {
        let &(page, _, _) = self.sheets().last().unwrap();
        let generation = self.1.nodes[&page].generation;
        let left = self.0.dismiss_dialog(page, generation, whole, 2);
        self.pump();
        left
    }
}

#[test]
fn a_routed_sheet_keeps_its_presenter_and_its_window() {
    let mut app = App::boot();
    assert_eq!((app.sheets(), app.placed("home")), (vec![], (true, false)));

    app.press("home-filters");
    let filters = app.page("filters");
    let [(page, group, stops)] = app.sheets()[..] else {
        panic!("{:?}", app.sheets());
    };
    assert_eq!((page, stops), (filters, "large 50%"));
    assert_ne!(group, 0);
    assert_eq!(
        app.placed("home"),
        (true, false),
        "the page behind the sheet"
    );
    assert_eq!(app.placed("filters"), (false, true));

    // The sheet reports its size and the group follows it. The page behind keeps its own.
    let generation = app.1.nodes[&filters].generation;
    assert!(app.0.resize_sheet(filters, generation, 390.0, 400.0));
    app.pump();
    assert_eq!(app.1.nodes[&filters].frame[3], 400.0);
    assert_eq!(app.1.nodes[&app.page("home")].frame[3], 844.0);

    // A push changes the page and not the window.
    app.press("filters-range");
    let range = app.page("range");
    assert_eq!(app.sheets(), [(range, group, "large 50%")]);
    assert_eq!(app.placed("filters"), (false, false));
    assert_eq!(app.placed("range"), (false, true));
    assert_eq!(app.placed("home"), (true, false));
    assert_eq!(app.1.nodes[&range].frame[3], 400.0);
    assert!(
        !app.0.resize_sheet(filters, generation, 390.0, 300.0),
        "a page that is not shown"
    );

    // Back leaves one page. A swipe leaves the group.
    assert!(app.leave(false));
    assert_eq!(app.sheets(), [(filters, group, "large 50%")]);
    app.press("filters-range");
    assert!(app.leave(true));
    assert_eq!((app.sheets(), app.placed("home")), (vec![], (true, false)));
    assert!(app.1.any_by_test_id("page-filters").is_empty());
}

#[test]
fn a_page_that_handles_back_is_asked_before_its_sheet_closes() {
    let mut app = App::boot();
    app.press("home-draft");
    for whole in [true, false] {
        app.leave(whole);
        assert_eq!(app.sheets().len(), 1, "whole={whole}");
    }
    assert!(app.1.nodes.values().any(|n| n.text == "draft 2"));
}

#[test]
fn a_modal_without_heights_covers_the_window_and_the_sheet_below() {
    let mut app = App::boot();
    app.press("home-filters");
    app.press("filters-help");
    assert_eq!(app.sheets(), []);
    assert_eq!(app.placed("help"), (true, false));
    assert_eq!(app.placed("home"), (false, false));
    assert!(app.0.back(3));
    app.pump();
    assert_eq!(app.sheets().len(), 1);
    assert_eq!(app.placed("home"), (true, false));
}
