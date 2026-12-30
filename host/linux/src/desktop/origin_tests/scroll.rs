//! `scrollMetrics` and `scrollBy` in a window that shows a collection.
use super::*;

#[test]
fn seeded_collection_reads_where_a_scroller_is() {
    let root = tempfile::tempdir().unwrap();
    let source = with_controls(
        r#"  state heard = "Nothing heard"
  state seen = "Nothing read"
  action moved(x: number, y: number, e: ScrollEvent)
    heard = `Heard ${e.scrollTop} ${e.scrollHeight} ${e.clientHeight}`
  action look
    seen = (match scrollMetrics("feed") { case some(m) => `Saw ${m.scrollTop} ${m.scrollHeight} ${m.clientHeight}`, case none => "None" })"#,
        r#"button "Look" press=look
        text `${heard}`
        text `${seen}`
        scroll id="feed" scroll=moved testId="sample" height=60 flex-shrink=0
          column height=500 flex-shrink=0"#,
    );
    let entry = LaunchUrl::default();
    device(root.path(), &source, entry, |input, pages| {
        let look = |frame: &Frame| {
            input.send(Action::Presented(frame.receipt.id)).unwrap();
            let button = target(frame, "Look").unwrap();
            input.send(Action::Press(button)).unwrap();
        };
        let mut shown = |text: &str| wait_for(input, pages, |f| target(f, text).is_some());
        let first = shown("Nothing read");
        look(&first);
        let still = shown("Saw 0 500 60");
        let mut controls = still.controls.iter();
        let scroller = controls.find(|c| c.meta.test_id.as_deref() == Some("sample"));
        let scroller = scroller.unwrap().target;
        input.send(Action::Presented(still.receipt.id)).unwrap();
        let position = exact_engine_api::ScrollPosition {
            offset: 120.,
            maximum: 440.,
        };
        input.send(Action::Scroll(scroller, position)).unwrap();
        look(&shown("Heard 120 500 60"));
        shown("Saw 120 500 60");
    });
}

const COMMANDS: &str = r#"  state late = false
  action unfold
    late = true
    scrollIntoView("late", 30, block="start")
  action down
    scrollBy("feed", 0, 40)
    scrollBy(5, 6)
  action element
    scrollIntoView("last", block="center", behavior="smooth")
  action row
    scrollIntoView("rows", 30, block="end")"#;

const SCROLLERS: &str = r#"button "Down" press=down
        button "Element" press=element
        button "Row" press=row
        button "Open" press=unfold
        scroll document id="feed" height=60 flex-shrink=0
          column height=500 flex-shrink=0
          text "Last" id="last" height=20 flex-shrink=0
          column height=500 flex-shrink=0
        scroll id="outer" height=80 flex-shrink=0
          column height=300 flex-shrink=0
          list id="rows" virtualized=true listStyle="none" height=100 flex-shrink=0 estimated-item-height=20
            for n in range(40) key=n
              text `Row ${n}` height=20
          column height=300 flex-shrink=0
        if late
          list id="late" virtualized=true listStyle="none" height=100 flex-shrink=0 estimated-item-height=20
            for n in range(40) key=n
              text `Late ${n}` height=20"#;

#[test]
fn seeded_collection_hands_scrolls_to_its_window() {
    use crate::host::{reveal::Edge, Aimed};
    let root = tempfile::tempdir().unwrap();
    let source = with_controls(COMMANDS, SCROLLERS);
    device(
        root.path(),
        &source,
        LaunchUrl::default(),
        |input, pages| {
            let mut shown = wait_for(input, pages, |f| target(f, "Row 0").is_some());
            let mut act = |name: &str| {
                input.send(Action::Presented(shown.receipt.id)).unwrap();
                let button = target(&shown, name).unwrap();
                input.send(Action::Press(button)).unwrap();
                shown = wait_for(input, pages, |f| !f.aim.is_empty());
                let rows = ["Row 30", "Late 30"].map(|row| target(&shown, row));
                (std::mem::take(&mut shown.aim), rows)
            };
            let (aims, _) = act("Down");
            let by = |x: f32, y: f32| Aimed::ScrollBy([x, y].map(f32::to_bits));
            let [(feed, first), (page, second)] = &aims[..] else {
                panic!("{aims:?}");
            };
            assert_eq!((first, second, feed), (&by(0., 40.), &by(5., 6.), page));
            let (aims, _) = act("Element");
            let [(_, Aimed::Reveal(align))] = aims[..] else {
                panic!("{aims:?}");
            };
            assert_eq!((align.block, align.smooth), (Edge::Center, true));
            // The frame that asks for the row also shows it.
            let (aims, [row, _]) = act("Row");
            let [(_, Aimed::ScrollWithin(aim))] = aims[..] else {
                panic!("{aims:?}");
            };
            assert_eq!(aim.within.map(f64::from_bits), [31. * 20. - 100.; 2]);
            assert!(row.is_some());
            // So does the frame that brings the list.
            let (aims, [_, row]) = act("Open");
            let [(_, Aimed::ScrollWithin(aim))] = aims[..] else {
                panic!("{aims:?}");
            };
            assert_eq!(aim.within.map(f64::from_bits), [30. * 20.; 2]);
            assert!(row.is_some());
        },
    );
}

#[cfg(all(feature = "commands", feature = "context-menus"))]
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_collection_window_scrolls() {
    use crate::desktop::{
        forms::tests::beside_a_collection,
        layers::tests::Hand,
        scroll::keyed_tests::{port_of, press, rests},
    };
    let hand = async {
        let hand = Hand::opened("Row 0").await;
        let feed = port_of(&hand, "Last");
        press(&hand, "Down");
        // Both calls name this scroller.
        rests(&hand, &feed, "Last", 500 - 46).await;
        press(&hand, "Element");
        rests(&hand, &feed, "Last", 20).await;
        press(&hand, "Row");
        hand.shows("Row 30").await;
        let list = port_of(&hand, "Row 30");
        rests(&hand, &list, "Row 30", 80).await;
        // The list is taller than the scroller around it, which follows the row.
        let outer = list.parent().unwrap();
        let outer = outer.ancestor(gtk4::ScrolledWindow::static_type()).unwrap();
        rests(&hand, &outer.downcast().unwrap(), "Row 30", 60).await;
        press(&hand, "Open");
        hand.shows("Late 30").await;
        rests(&hand, &port_of(&hand, "Late 30"), "Late 30", 0).await;
        hand.0.close();
    };
    let source = format!(
        "component App:\n{COMMANDS}\n  view:\n    column width=300:\n      {}\n",
        SCROLLERS.replace("\n  ", "\n")
    );
    let name = "origin::tests::scroll::seeded_a_collection_window_scrolls";
    beside_a_collection(name, &source, hand);
}
