//! When `reachstart` asks for earlier rows (LLP 1172.002.001).
use super::*;

fn transcript(count: u32, pad: u32, height: i32) -> (Session, SlotId) {
    let opening = if pad > 0 { "start" } else { "end" };
    let plan = contract::compile(&format!(
        r#"component App:
  state count = {count}
  action earlier:
    count = count + 1
  view:
    list testId="window" height="100%" box-sizing="border-box" padding-top={pad} width=120 listStyle="none" virtualized=true estimated-item-height=100 reach-margin="2400px" scroll-start="{opening}" reachstart=earlier:
      for i in range(count) key=(count - i):
        view height=100
"#
    ))
    .unwrap();
    let links = crate::Links {
        native: Some(
            &const { crate::native_tables::NativeTables::DYNAMIC.with_windows_display(true) },
        ),
        ..crate::DYNAMIC
    };
    let links = if pad > 0 {
        crate::DYNAMIC.in_column(crate::StyleColumn::Ios)
    } else {
        links.in_column(crate::StyleColumn::Neutral)
    };
    let port = Constraints::new(120 * 64, height);
    let mut s = crate::boot_selected(&plan, 1, port, "/", 0., links).unwrap();
    let id = s.target("window").unwrap();
    drain(&mut s);
    (s, id)
}

fn reported_edge(s: &mut Session, id: SlotId, at: f64) -> Option<EventKind> {
    let edge = s.report_window(id, at).unwrap().edge;
    drain(s);
    edge
}

#[test]
fn reachstart_waits_for_travel_when_the_rows_overflow() {
    let start = Some(EventKind::Reachstart);
    for (count, top, pad) in [(1, 0., 100), (1, 0., 0), (23, 2167., 0)] {
        let (mut s, id) = transcript(count, pad, 133 * 64);
        let fits = count == 1 && pad == 0;
        assert_eq!(
            reported_edge(&mut s, id, top),
            fits.then_some(EventKind::Reachstart)
        );
        assert_eq!(reported_edge(&mut s, id, top), None);
        if count == 23 {
            s.resize_roots(&[id], Constraints::new(120 * 64, 233 * 64))
                .unwrap();
            drain(&mut s);
            let top = top - 100.;
            assert_eq!(reported_edge(&mut s, id, top), None);
            assert_eq!(reported_edge(&mut s, id, top - 1.), start);
            assert_eq!(reported_edge(&mut s, id, top - 2.), None);
            s.action(exact_plan::ActionsId(0), &[]).unwrap();
            drain(&mut s);
            assert_eq!(reported_edge(&mut s, id, top + 98.), None);
            assert_eq!(reported_edge(&mut s, id, top + 97.), start);
        }
    }
}

#[test]
fn rounding_and_growth_are_no_travel_toward_the_start() {
    let start = Some(EventKind::Reachstart);
    let (mut s, id) = transcript(23, 0, 133 * 64 + 32);
    let prepare = crate::lists::WindowTarget::PrepareEnd;
    for _ in 0..3 {
        let (_, end) = s.window_position(id).unwrap();
        s.measure_window(id, end, prepare).unwrap();
        drain(&mut s);
    }
    assert_eq!(s.window_position(id), Some((2166.5, 2166.5)));
    // The host rests on a whole pixel. Steps of half a point then add up.
    for (at, edge) in [(2166., None), (2165.5, None), (2165., start)] {
        assert_eq!(reported_edge(&mut s, id, at), edge, "{at}");
    }
    let page = |s: &mut Session| {
        s.action(exact_plan::ActionsId(0), &[]).unwrap();
        drain(s);
    };
    page(&mut s);
    assert_eq!(reported_edge(&mut s, id, 2264.5), None);
    assert_eq!(reported_edge(&mut s, id, 1500.), start);
    page(&mut s);
    assert_eq!(reported_edge(&mut s, id, 1600.), None);
    let grow = |s: &mut Session, by| {
        s.resize_roots(&[id], Constraints::new(120 * 64, (133 + by) * 64 + 32))
            .unwrap();
        drain(s);
    };
    // The host keeps the rows at the bottom edge in place.
    grow(&mut s, 50);
    assert_eq!(reported_edge(&mut s, id, 1550.), None);
    // A jump after growth is still a scroll.
    grow(&mut s, 100);
    assert_eq!(reported_edge(&mut s, id, 0.), start);
}
