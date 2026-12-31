//! The widgets that show pictures of their own: a video and a canvas. The page draws their boxes, and
//! the stage shows their pictures between what the page has before them and what it has after them.
use super::*;
use graphene::Point;

/// Whether this control is one.
pub(super) fn shows(c: &Control) -> bool {
    match c.kind {
        #[cfg(feature = "videos")]
        Kind::Video => c.video.is_some(),
        #[cfg(feature = "surfaces")]
        Kind::Canvas => c.drawn.is_some(),
        _ => false,
    }
}

/// Such a control, as the worker knows it.
pub(super) struct View {
    pub node: u32,
    /// The dialog or popover that it is in.
    pub within: Option<u32>,
    /// Where the page has it.
    pub at: [f32; 2],
}

/// The widgets of a stage that show pictures of their own, by their nodes.
#[derive(Default)]
pub(super) struct Views(HashMap<u32, (glib::WeakRef<Widget>, [f32; 2])>);

impl Views {
    /// Takes those that a new scene has. One that is gone stays while its widget plays an exit.
    pub fn take(
        &mut self,
        views: impl Iterator<Item = View>,
        widget: impl Fn(u32) -> Option<Widget>,
    ) {
        self.0.retain(|_, (widget, _)| {
            let widget = widget.upgrade();
            widget.is_some_and(|widget| widget.root().is_some())
        });
        let views = views.filter_map(|view| {
            let widget = widget(view.node)?;
            Some((view.node, (widget.downgrade(), view.at)))
        });
        self.0.extend(views);
    }

    /// Shows the picture of a node, if it is one of them.
    pub fn show(&self, snapshot: &gtk4::Snapshot, node: u32) {
        let Some((widget, [left, top])) = self.0.get(&node) else {
            return;
        };
        let Some(widget) = widget.upgrade().filter(|widget| widget.is_mapped()) else {
            return;
        };
        snapshot.save();
        snapshot.translate(&Point::new(*left, *top));
        #[cfg(feature = "videos")]
        if let Some(video) = widget.downcast_ref::<video::View>() {
            video.paint(snapshot);
        }
        #[cfg(feature = "surfaces")]
        if let Some(canvas) = widget.downcast_ref::<surface::View>() {
            canvas.paint(snapshot);
        }
        snapshot.restore();
    }
}

/// The stage that this widget is over.
pub(super) fn stage(widget: &Widget) -> Option<Stage> {
    let mut around = std::iter::successors(widget.parent(), |widget| widget.parent());
    around.find_map(|widget| widget.first_child()?.downcast().ok())
}

/// Shows the new picture of such a widget.
#[cfg(any(feature = "videos", feature = "surfaces"))]
pub(in crate::desktop) fn redraw(widget: &impl IsA<Widget>) {
    stage(widget.upcast_ref())
        .iter()
        .for_each(Stage::queue_draw);
}
