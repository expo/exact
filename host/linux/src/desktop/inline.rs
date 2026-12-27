//! Hit boxes in the Pango lines used by both presenters.
use super::*;
use crate::Rect;

#[derive(Clone, PartialEq)]
pub(super) struct Span {
    pub target: Target,
    pub start: i32,
    pub end: i32,
}

pub(super) fn spans(c: &Control) -> &[Span] {
    c.inner.as_ref().map_or(&[], |i| &i.spans)
}

type Hits = Vec<(Target, Rect)>;

pub(super) fn crossing(tx: &Sender<Action>, previous: &mut Hits, next: Hits) {
    for (t, _) in previous
        .iter()
        .filter(|(t, _)| !next.iter().any(|(n, _)| n == t))
    {
        let _ = tx.send(Action::Hover(*t, None));
    }
    for (t, r) in next.iter().filter(|t| !previous.contains(t)) {
        let _ = tx.send(Action::Hover(
            *t,
            Some([r.x, r.y, r.w, r.h].map(|v| v as f32)),
        ));
    }
    *previous = next;
}

pub(super) fn hit(
    spans: &[Span],
    line: &pango::LayoutLine,
    origin: (f64, f64),
    point: (f64, f64),
    hits: &mut Hits,
) {
    let px = |u: i32| f64::from(u) / f64::from(pango::SCALE);
    let logical = line.extents().1;
    let top = origin.1 + px(logical.y());
    let bottom = top + px(logical.height());
    if point.1 < top || point.1 >= bottom {
        return;
    }
    let start = line.start_index();
    let end = start + line.length();
    for span in spans {
        let a = span.start.max(start);
        let b = span.end.min(end);
        if a >= b {
            continue;
        }
        let mut rect: Option<Rect> = None;
        let mut emit = |rect: Option<Rect>| {
            if let Some(r) =
                rect.filter(|r| r.contains(point.0.floor() as i32, point.1.floor() as i32))
            {
                hits.push((span.target, r));
            }
        };
        for pair in line.x_ranges(a, b).chunks_exact(2) {
            let left = (origin.0 + px(pair[0])).round() as i32;
            let right = (origin.0 + px(pair[1])).round() as i32;
            let r = Rect::new(
                left,
                top.round() as i32,
                right - left,
                (bottom.round() - top.round()) as i32,
            );
            if let Some(old) = rect.filter(|old| old.x + old.w == left) {
                rect = Some(old.span(r));
            } else {
                emit(rect);
                rect = Some(r);
            }
        }
        emit(rect);
    }
}

pub(super) fn attach(label: &Label, tx: Sender<Action>, spans: Rc<Vec<Span>>) {
    let motion = gtk4::EventControllerMotion::new();
    let previous = Rc::new(RefCell::new(Vec::new()));
    let update = {
        let previous = previous.clone();
        let tx = tx.clone();
        move |controller: &gtk4::EventControllerMotion, x: f64, y: f64| {
            let Some(label) = controller.widget().and_downcast::<Label>() else {
                return;
            };
            let Some(root) = label.root().and_downcast::<Window>() else {
                return;
            };
            let Some(bounds) = label.compute_bounds(&root) else {
                return;
            };
            let (dx, dy) = label.layout_offsets();
            let mut hits = Vec::new();
            let layout = label.layout();
            let mut iter = layout.iter();
            loop {
                let px = |n: i32| f64::from(n) / f64::from(pango::SCALE);
                if let Some(line) = iter.line_readonly() {
                    hit(
                        &spans,
                        &line,
                        (f64::from(dx), f64::from(dy) + px(iter.baseline())),
                        (x, y),
                        &mut hits,
                    );
                }
                if !iter.next_line() {
                    break;
                }
            }
            for (_, r) in &mut hits {
                r.x += bounds.x().round() as i32;
                r.y += bounds.y().round() as i32;
            }
            crossing(&tx, &mut previous.borrow_mut(), hits);
        }
    };
    motion.connect_enter(update.clone());
    motion.connect_motion(update);
    motion.connect_leave(move |_| crossing(&tx, &mut previous.borrow_mut(), Vec::new()));
    label.add_controller(motion);
}

#[test]
fn wrapped_hover_tracks_the_line_and_leaves_in_the_margin() {
    use pango::prelude::FontMapExt;
    let layout = pango::Layout::new(&pangocairo::FontMap::default().create_context());
    layout.set_text("before one two three");
    layout.set_width(crate::shaped::units(48.));
    let target = Target {
        visit: 1,
        node: 2,
        generation: 3,
    };
    let spans = [Span {
        target,
        start: 7,
        end: 20,
    }];
    let mut hits = Vec::new();
    let mut iter = layout.iter();
    loop {
        let line = iter.line_readonly().unwrap();
        let y = f64::from(iter.baseline()) / 1024.;
        let offset = (12., y);
        hit(&spans, &line, offset, (13., y - 1.), &mut hits);
        hit(&spans, &line, offset, (11., y - 1.), &mut hits);
        if !iter.next_line() {
            break;
        }
    }
    assert!(hits.len() >= 2);
    assert!(hits.windows(2).all(|pair| pair[0].1.y < pair[1].1.y));
    assert!(hits
        .iter()
        .all(|(t, r)| *t == target && r.x == 12 && r.y > 0 && r.w > 0));
}
