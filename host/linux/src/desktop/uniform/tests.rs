//! What a window of the desktop shows, against its widgets.
use super::{
    super::layers::tests::{in_window, Hand},
    Words,
};
use gtk4::{gdk, glib, graphene, prelude::*, ScrolledWindow, Widget, Window};
use std::time::Duration;

const PAGE: &str = r##"component App:
  state on = false
  action flip:
    on = !on
  view:
    column width="100%" background-color="#ffffff":
      button aria-label="First" press=flip appearance="none" width=101 height=51 margin-left=21 flex-shrink=0 background-color=(on ? "#b4361e" : "#5856d6")
      scroll height=150 width=300 flex-shrink=0 background-color="#fde68a":
        for i in [1, 2, 3, 4, 5, 6, 7, 8, 9] key=i:
          button aria-label=`Row ${i}` press=flip appearance="none" width=(80 + i) height=40 margin=5 flex-shrink=0 background-color="#0a62d6"
      button aria-label="Ask" appearance="none" width=90 height=30 flex-shrink=0 background-color="#101010" command="show-modal" commandfor="ask"
      text "العربية 日本語 text" color="#0f766e" font-size=40
      column height=900 flex-shrink=0
      button aria-label="Last" press=flip appearance="none" width=77 height=33 flex-shrink=0 background-color="#0f766e"
      button aria-label="End" appearance="none" width=70 height=40 flex-shrink=0 background-color="#101010"
      dialog id="ask" aria-label="Question" width=200 height=100:
        column width="100%" height="100%" background-color="#e0f7ff":
          button aria-label="Inside" press=flip appearance="none" width=60 height=30 margin=10 background-color="#1c7a3c"
"##;

/// Every pixel of a window that has drawn, as red, green, blue and opacity, and how many are in a row.
fn pixels(window: &Window) -> Option<(Vec<u8>, usize)> {
    let (width, height) = (window.width() as f32, window.height() as f32);
    let snapshot = gtk4::Snapshot::new();
    gtk4::WidgetPaintable::new(Some(window)).snapshot(
        snapshot.upcast_ref::<gdk::Snapshot>(),
        width.into(),
        height.into(),
    );
    let node = snapshot.to_node()?;
    let whole = graphene::Rect::new(0., 0., width, height);
    let texture = window
        .renderer()
        .unwrap()
        .render_texture(node, Some(&whole));
    let mut reader = gdk::TextureDownloader::new(&texture);
    reader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = reader.download_bytes();
    Some((bytes.to_vec(), stride / 4))
}

/// The kinds and sizes of the widgets that show.
fn sizes(widget: &Widget) -> Vec<(glib::Type, i32, i32)> {
    let mut all = vec![(widget.type_(), widget.width(), widget.height())];
    let children = std::iter::successors(widget.first_child(), |w| w.next_sibling());
    all.extend(children.filter(|w| w.is_mapped()).flat_map(|w| sizes(&w)));
    all
}

/// The first widget that shows and that `is` wants.
fn find(widget: &Widget, is: &dyn Fn(&Widget) -> bool) -> Option<Widget> {
    if widget.is_mapped() && is(widget) {
        return Some(widget.clone());
    }
    let children = std::iter::successors(widget.first_child(), |w| w.next_sibling());
    children.into_iter().find_map(|child| find(&child, is))
}

/// The widget of the box of this size, which no other box of the page has.
fn sized(window: &Window, size: (i32, i32)) -> Option<Widget> {
    find(window.upcast_ref(), &|w| (w.width(), w.height()) == size)
}

/// Where the pixels of a box are not of its colour, or those around it are.
fn misplaced(window: &Window, size: (i32, i32), colour: [u8; 3]) -> Option<String> {
    let Some(widget) = sized(window, size) else {
        return Some(format!("no widget is {size:?}"));
    };
    let bounds = widget.compute_bounds(window).unwrap();
    let Some((pixels, row)) = pixels(window) else {
        return Some("the window has not drawn".into());
    };
    // What scrolled out of the window has no colour.
    let at = |x: f32, y: f32| {
        let inside = x >= 0. && y >= 0. && x < window.width() as f32;
        let at = (y as usize * row + x as usize) * 4;
        inside && pixels.get(at..at + 3) == Some(&colour)
    };
    let (left, top) = (bounds.x(), bounds.y());
    let (right, bottom) = (left + bounds.width() - 1., top + bounds.height() - 1.);
    let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
    let inside = corners.iter().all(|(x, y)| at(*x, *y));
    let around = [(left, bottom + 1.), (right + 1., top)];
    let alone = around.iter().all(|(x, y)| !at(*x, *y));
    let around = std::iter::successors(scroller(&widget), |s| scroller(&s.parent()?));
    let scrolled: Vec<_> = around.map(|s| s.vadjustment().value()).collect();
    (!inside || !alone).then(|| {
        format!("{size:?} at {left} {top} of {scrolled:?}, inside {inside}, alone {alone}")
    })
}

async fn shows(window: &Window, size: (i32, i32), colour: [u8; 3]) -> Widget {
    let mut last = None;
    for _ in 0..200 {
        last = misplaced(window, size, colour);
        if last.is_none() {
            return sized(window, size).unwrap();
        }
        glib::timeout_future(Duration::from_millis(25)).await;
    }
    panic!("{}", last.unwrap());
}

fn scroller(widget: &Widget) -> Option<ScrolledWindow> {
    widget
        .ancestor(ScrolledWindow::static_type())
        .and_downcast()
}

const FIRST: (i32, i32) = (101, 51);
const LAST: (i32, i32) = (77, 33);
const ROW: [u8; 3] = [0x0a, 0x62, 0xd6];
const TEAL: [u8; 3] = [0x0f, 0x76, 0x6e];

fn row(nth: i32) -> (i32, i32) {
    (80 + nth, 40)
}

async fn window() -> Window {
    let mut open = Vec::new();
    for _ in 0..200 {
        glib::timeout_future(Duration::from_millis(25)).await;
        let windows = Window::list_toplevels();
        open = windows.iter().flat_map(sizes).collect();
        let mut windows = windows.into_iter().filter_map(|w| w.downcast().ok());
        if let Some(window) = windows.find(|w| sized(w, FIRST).is_some()) {
            return window;
        }
    }
    panic!("no window has the first box: {open:?}");
}

#[test]
#[ignore = "requires a Wayland display and a GPU with Vulkan"]
fn the_picture_is_where_the_widgets_are() {
    let name = "uniform::tests::the_picture_is_where_the_widgets_are";
    in_window(name, contract::compile(PAGE).unwrap(), async {
        let window = window().await;
        shows(&window, FIRST, [0x58, 0x56, 0xd6]).await;
        shows(&window, row(1), ROW).await;
        let renderer = window.renderer().unwrap();
        assert_eq!(renderer.type_().name(), "GskVulkanRenderer");
        let list = scroller(&shows(&window, row(3), ROW).await).unwrap();
        let list = list.vadjustment();

        // The desktop's fonts write what the renderer's own do not have.
        let words = find(window.upcast_ref(), &|w| w.is::<Words>()).unwrap();
        let bounds = words.compute_bounds(&window).unwrap();
        let (all, across) = pixels(&window).unwrap();
        let inked = |x: &usize| {
            let mut column = bounds.y() as usize..(bounds.y() + bounds.height()) as usize;
            column.any(|y| all[(y * across + x) * 4..][..3] == TEAL)
        };
        let columns = bounds.x() as usize..(bounds.x() + bounds.width()) as usize;
        assert!(columns.filter(inked).count() > 80);

        // A list and the page scroll, each to where its last box shows.
        list.set_value(list.upper());
        shows(&window, row(9), ROW).await;
        shows(&window, row(7), ROW).await;
        let last = sized(&window, LAST).unwrap();
        let page = scroller(&last).unwrap().vadjustment();
        page.set_value(page.upper());
        shows(&window, LAST, TEAL).await;

        // A press changes the page, which is then drawn again where it is.
        last.activate();
        page.set_value(0.);
        shows(&window, FIRST, [0xb4, 0x36, 0x1e]).await;
        shows(&window, row(9), ROW).await;

        sized(&window, (90, 30)).unwrap().activate();
        shows(&window, (60, 30), [0x1c, 0x7a, 0x3c]).await;
        std::process::exit(0);
    });
}

const STATES: &str = r##"style key:
  background-color="#5856d6"
  :hover:
    background-color="#0a62d6"
  :focus-visible:
    background-color="#1c7a3c"
  :active:
    background-color="#b4361e"
style shy:
  opacity=0
  :hover:
    opacity=1

component App:
  view:
    column width="100%" background-color="#ffffff":
      button aria-label="First" appearance="none" width=101 height=51 margin=20 flex-shrink=0 style=key
      row width=77 height=33 flex-shrink=0 style=shy:
        box width=60 height=30 background-color="#0f766e"
"##;

#[test]
#[ignore = "requires a Wayland display and a GPU with Vulkan"]
fn a_widgets_states_change_the_page() {
    let name = "uniform::tests::a_widgets_states_change_the_page";
    in_window(name, contract::compile(STATES).unwrap(), async {
        use gtk4::StateFlags as Flags;
        let window = window().await;
        let first = shows(&window, FIRST, [0x58, 0x56, 0xd6]).await;
        first.set_state_flags(Flags::PRELIGHT, false);
        shows(&window, FIRST, [0x0a, 0x62, 0xd6]).await;
        first.set_state_flags(Flags::ACTIVE, false);
        shows(&window, FIRST, [0xb4, 0x36, 0x1e]).await;
        first.unset_state_flags(Flags::ACTIVE | Flags::PRELIGHT);
        shows(&window, FIRST, [0x58, 0x56, 0xd6]).await;

        first.add_css_class("exact-keyed");
        shows(&window, FIRST, [0x1c, 0x7a, 0x3c]).await;

        // What is in a box takes the box's opacity.
        let shy = sized(&window, LAST).unwrap();
        shy.set_state_flags(Flags::PRELIGHT, false);
        let bounds = shy.compute_bounds(&window).unwrap();
        let shown = || {
            let (all, across) = pixels(&window)?;
            let at = (bounds.y() as usize + 9) * across + bounds.x() as usize + 9;
            Some(all[at * 4..][..3] == TEAL)
        };
        while shown() != Some(true) {
            glib::timeout_future(Duration::from_millis(25)).await;
        }
        shy.unset_state_flags(Flags::PRELIGHT);
        while shown() != Some(false) {
            glib::timeout_future(Duration::from_millis(25)).await;
        }
        std::process::exit(0);
    });
}

#[test]
#[ignore = "requires a Wayland display and a GPU with Vulkan"]
fn a_dialog_gives_its_first_focus_to_a_link() {
    let source = r##"component App:
  view:
    column width="100%":
      button aria-label="First" command="show-modal" commandfor="ask" appearance="none" width=101 height=51
      dialog id="ask" aria-label="Question" width=200 height=100:
        text "[Read](https://example.test)" markup="markdown"
        button aria-label="Inside" commandfor="ask" command="close" appearance="none" width=60 height=30
"##;
    let name = "uniform::tests::a_dialog_gives_its_first_focus_to_a_link";
    in_window(name, contract::compile(source).unwrap(), async {
        let window = window().await;
        sized(&window, FIRST).unwrap().activate();
        while sized(&window, (60, 30)).is_none() {
            glib::timeout_future(Duration::from_millis(25)).await;
        }
        let focus = gtk4::prelude::GtkWindowExt::focus(&window).unwrap();
        assert!(focus.parent().is_some_and(|w| w.is::<Words>()), "{focus:?}");
        std::process::exit(0);
    });
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_ctrl_c_copies_the_selected_words_beside_a_field() {
    let source = r##"component App:
  view:
    column width="100%":
      button aria-label="First" appearance="none" width=101 height=51
      text "Plain words" width=200 height=30
      text "Other lines" width=201 height=30
      input value="note" aria-label="Note" width=200 height=40
"##;
    let name = "uniform::tests::seeded_ctrl_c_copies_the_selected_words_beside_a_field";
    in_window(name, contract::compile(source).unwrap(), async {
        window().await;
        let hand = Hand::opened("note").await;
        let words = |width| {
            let is = |w: &Widget| w.is::<Words>() && w.width() == width;
            find(hand.0.upcast_ref(), &is).unwrap()
        };
        let twice = ["click", "--repeat", "2", "--delay", "40", "1"];
        let select = async |width, across| hand.over(&words(width), across, &twice).await;
        hand.0.clipboard().set_text("before");
        select(200, 0.05).await;
        hand.key("ctrl+c").await;
        hand.copied("Ctrl+C", "Plain").await;

        hand.click("1", "note").await;
        hand.focused("note").await;
        select(201, 0.05).await;
        hand.key("ctrl+c").await;
        hand.copied("Ctrl+C beside a field", "Other").await;
        // What the person selects in the field ends the selection in the text.
        hand.key("ctrl+a").await;
        hand.key("ctrl+c").await;
        hand.copied("Ctrl+C in the field", "note").await;
        hand.0.clipboard().set_text("before");
        hand.key("End").await;
        hand.key("ctrl+c").await;
        hand.key("x").await;
        hand.shows("notex").await;
        hand.copied("Ctrl+C with nothing selected", "before").await;
        select(200, 0.05).await;
        hand.key("ctrl+Insert").await;
        hand.copied("Ctrl+Insert beside a field", "Plain").await;
        std::process::exit(0);
    });
}
