//! Which rows the first pass of a scroll makes where the estimate is wrong.
use super::*;
use crate::lists::WindowTarget;

/// A list whose rows are as high as `heights` says and whose estimate is `estimate`.
fn open(estimate: f64, heights: &[f64]) -> (Session, SlotId) {
    let source = format!(
        r#"component App:
  state rows: number[] = []
  action set_rows(next: number[]):
    rows = next
  view:
    list listStyle="none" virtualized=true estimated-item-height={estimate} height=720 width=160 id="list" testId="list":
      for row, i in rows key=i:
        view height=row
"#
    );
    let plan = Plan::decode(&contract::compile(&source).unwrap().encode()).unwrap();
    let mut s = crate::boot(&plan, 1, Constraints::new(160 * 64, 720 * 64)).unwrap();
    let id = s.target("list").unwrap();
    let heights = heights.iter().map(|&height| Value::Number(height));
    s.action(ActionsId(0), &[Value::list(heights.collect())])
        .unwrap();
    settle(&mut s, id, 0.);
    (s, id)
}

#[test]
fn a_scroll_makes_no_row_that_it_drops_again() {
    for estimate in [12., 48., 120., 300.] {
        let (mut s, id) = open(estimate, &[120.; 600]);
        for step in 1..40 {
            let before = rows(&s, id);
            let made = s.core().table_work().read().rows_rendered;
            settle(&mut s, id, f64::from(step) * 250.);
            let made = s.core().table_work().read().rows_rendered - made;
            if cfg!(debug_assertions) {
                let new = rows(&s, id).difference(&before).count() as u64;
                assert_eq!(made, new, "estimate {estimate}, step {step}");
            }
        }
    }
}

#[test]
fn a_scroll_ends_with_the_rows_that_its_window_asks_for() {
    let mut seed = 7u32;
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    };
    for estimate in [12., 48., 300.] {
        let heights: Vec<_> = (0..600)
            .map(|_| f64::from([20, 30, 60, 200, 900][random(5) as usize] + random(9)))
            .collect();
        let (mut s, id) = open(estimate, &heights);
        let mut at = 0.;
        for step in 0..120 {
            let by = f64::from(random(500)) - if step > 60 { 400. } else { 60. };
            at = (at + by).clamp(0., s.window_position(id).unwrap().1);
            settle(&mut s, id, at);
            at = s.window_position(id).unwrap().0;
            let list = s.list(id).unwrap();
            let window = list.row_window(&list.index.borrow(), 720.).unwrap();
            let wanted: Vec<_> = window.segments.into_iter().flatten().collect();
            let mounted: Vec<_> = list.mounted_row_indices().collect();
            assert_eq!(mounted, wanted, "estimate {estimate}, step {step} at {at}");
        }
    }
}

/// A reveal measures once, so its first pass has to mount the row.
#[test]
fn a_reveal_after_a_scroll_mounts_its_row() {
    let (mut s, id) = open(24., &[160.; 60]);
    settle(&mut s, id, 432.);
    settle(&mut s, id, 864.);
    let row = Value::Number(40.);
    assert!(s.seek_window_by_id("list", &row).unwrap());
}

#[test]
fn a_jump_to_the_end_takes_no_more_passes() {
    let (mut s, id) = open(12., &[120.; 60]);
    let mut at = s.window_position(id).unwrap().1;
    for pass in 1.. {
        let frame = s.measure_window(id, at, WindowTarget::End).unwrap();
        let (_, end) = s.window_position(id).unwrap();
        if frame.measured && end == frame.offset && end == frame.maximum {
            assert_eq!(pass, 3);
            return;
        }
        at = end;
    }
}

/// The rows that the first pass measures are far lower than those after them. If it stopped there,
/// the end would come above the reader's offset.
#[test]
fn a_scroll_to_the_estimated_end_does_not_jump() {
    let heights = [vec![200.; 11], vec![2.; 20], vec![200.; 40]].concat();
    let (mut s, id) = open(5., &heights);
    settle(&mut s, id, 300.);
    let (_, end) = s.window_position(id).unwrap();
    settle(&mut s, id, end);
    assert_eq!(s.window_position(id).unwrap().0, end);
}
