//! The widgets of a window by target, and the drawing area of one of them.
use super::*;

pub(super) fn drawing_area(widget: &Widget) -> DrawingArea {
    #[cfg(feature = "canvas-trial")]
    if let Some(overlay) = widget.downcast_ref::<gtk4::Overlay>() {
        return overlay.child().and_downcast().unwrap();
    }
    if let Some(button) = widget.downcast_ref::<Button>() {
        button
            .child()
            .and_downcast::<DrawingArea>()
            .unwrap_or_else(|| {
                let child = DrawingArea::new();
                child.set_accessible_role(gtk4::AccessibleRole::Presentation);
                button.set_child(Some(&child));
                child
            })
    } else {
        widget.clone().downcast::<DrawingArea>().unwrap()
    }
}

pub(super) type Widgets = HashMap<Target, Native>;

pub(super) fn refill(map: &mut Widgets, spare: Option<Widgets>, count: usize) -> Widgets {
    let n = map.len().min(count);
    let next = spare.filter(|s| (n..=n * 2).contains(&s.capacity()));
    std::mem::replace(map, next.unwrap_or_else(|| Widgets::with_capacity(n)))
}

pub(super) fn recycle(mut old: Widgets, live: usize) -> Option<Widgets> {
    let retired = !old.is_empty();
    old.clear();
    (retired && old.capacity() <= live * 2).then_some(old)
}
