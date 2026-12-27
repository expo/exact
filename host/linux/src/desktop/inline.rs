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

// Pango reports x_ranges in layout coordinates. The direct presenter aligns
// each line itself, so remove Pango's offset before adding the painted one.
#[cfg(feature = "wayland-desktop")]
pub(super) fn line_left(line: &pango::LayoutLine) -> f64 {
    let start = line.start_index();
    let ranges = line.x_ranges(start, start + line.length());
    f64::from(ranges.first().copied().unwrap_or(0)) / f64::from(pango::SCALE)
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

#[derive(Default)]
pub(super) struct Parts {
    pub spans: Vec<Span>,
    pub spaces: Vec<Piece>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Piece {
    pub space: crate::shaped::Space,
    pub node: u32,
    pub width: f32,
    pub graphic: Option<vector::Graphic>,
}

pub(super) fn spoken(scene: &exact_scene::Snapshot, text: &str, spaces: &[Piece]) -> String {
    let mut name = String::new();
    let mut at = 0;
    for part in spaces {
        let i = part.space.byte as usize;
        name.push_str(&text[at..i]);
        if part.space.height > 0. {
            if let Some(label) = scene.name(part.node) {
                name.push_str(&label);
            }
        }
        at = i + crate::shaped::JOIN.len();
    }
    name.push_str(&text[at..]);
    name
}

pub(super) fn spaces(c: &Control) -> &[Piece] {
    c.inner.as_ref().map_or(&[], |i| &i.spaces)
}

pub(super) fn draw(
    ctx: &cairo::Context,
    line: &pango::LayoutLine,
    origin: (f64, f64),
    spaces: &[Piece],
    dark: bool,
    ink: gdk::RGBA,
) -> Result<(), cairo::Error> {
    for piece in spaces {
        let Some(graphic) = &piece.graphic else {
            continue;
        };
        let i = piece.space.byte as i32;
        if !(line.start_index()..line.start_index() + line.length()).contains(&i) {
            continue;
        }
        let start = line.index_to_x(i, false);
        let end = line.index_to_x(i, true);
        let x = origin.0 + f64::from(start.min(end)) / f64::from(pango::SCALE);
        let (width, height) = (f64::from(piece.width), f64::from(piece.space.height));
        if f64::from(start.abs_diff(end)) / f64::from(pango::SCALE) + 0.01 < width {
            continue;
        }
        let inset = if start < end {
            f64::from(piece.space.width) - width
        } else {
            0.
        };
        ctx.save()?;
        ctx.translate(x + inset, origin.1 - height);
        graphic.draw(ctx, width, height, dark, ink)?;
        ctx.restore()?;
    }
    Ok(())
}

pub(super) fn label(widget: &Widget) -> Option<Label> {
    widget.clone().downcast::<Label>().ok().or_else(|| {
        widget
            .downcast_ref::<gtk4::Overlay>()?
            .child()
            .and_downcast::<Label>()
    })
}

// Leave authored joiners intact. Only the characters with a shape attribute are spacers.
pub(super) fn copy(
    text: &str,
    range: std::ops::Range<usize>,
    signs: impl Iterator<Item = u32>,
) -> String {
    let mut plain = String::new();
    let mut at = range.start;
    for byte in signs {
        let i = byte as usize;
        if i >= at && i < range.end {
            plain.push_str(&text[at..i]);
            at = i + crate::shaped::JOIN.len();
        }
    }
    plain.push_str(&text[at..range.end]);
    plain
}

pub(super) fn wrap(label: Label, c: &Control) -> Widget {
    if spaces(c).is_empty() {
        return label.upcast();
    }
    label.connect_copy_clipboard(|label| {
        let Some((a, b)) = label.selection_bounds() else {
            return;
        };
        let text = label.text();
        let byte = |index: i32| {
            text.char_indices()
                .nth(index as usize)
                .map_or(text.len(), |(i, _)| i)
        };
        let Some(attrs) = label.attributes() else {
            return;
        };
        let signs = attrs
            .attributes()
            .into_iter()
            .filter(|a| a.type_() == pango::AttrType::Shape)
            .map(|a| a.start_index());
        let plain = copy(&text, byte(a)..byte(b), signs);
        label.stop_signal_emission_by_name("copy-clipboard");
        label.clipboard().set_text(&plain);
    });
    let stack = gtk4::Overlay::new();
    stack.set_child(Some(&label));
    let area = DrawingArea::new();
    area.set_can_target(false);
    stack.add_overlay(&area);
    stack.upcast()
}

pub(super) fn update(widget: &Widget, label: &Label, c: &Control) {
    let Some(area) = widget.last_child().and_downcast::<DrawingArea>() else {
        return;
    };
    let spaces = spaces(c).to_vec();
    let dark = c.palette.dark;
    let label = label.clone();
    area.set_draw_func(move |_, ctx, _, _| {
        let (x, y) = label.layout_offsets();
        let layout = label.layout();
        let mut iter = layout.iter();
        loop {
            let px = |v: i32| f64::from(v) / f64::from(pango::SCALE);
            let rect = iter.line_extents().1;
            if let Some(line) = iter.line_readonly() {
                let origin = (
                    f64::from(x) + px(rect.x()),
                    f64::from(y) + px(iter.baseline()),
                );
                if let Err(error) = draw(ctx, &line, origin, &spaces, dark, label.color()) {
                    eprintln!("inline symbol drawing failed: {error}");
                }
            }
            if !iter.next_line() {
                break;
            }
        }
    });
    area.queue_draw();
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
