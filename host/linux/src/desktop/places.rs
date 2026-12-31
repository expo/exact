//! Where Tab goes on in a GTK window after the focused control has gone or cannot keep the focus
//! (HTML, "sequential focus navigation starting point", LLP 1231.000 D3).
use super::groups::{node, Groups, Keys, Node};
use super::recovery::mounted;
use super::*;
use gtk4::prelude::GtkWindowExt;
use gtk4::DirectionType;

/// Where the place is in relation to its element.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// The element itself had the focus.
    Own,
    /// The control that had the focus came later beside the element.
    After,
    /// It was the first control in the element.
    Inside,
}

#[derive(Clone, Copy)]
enum At {
    Element(Node),
    Root(usize),
}

/// The boxes of the window around the elements of the page and of the open dialog. A box that
/// draws nothing has no widget, so its elements can be right in one of these.
pub(super) type Roots = [Option<Fixed>; 3];

#[derive(Clone, Copy)]
pub(super) struct Place {
    at: At,
    side: Side,
}

impl Place {
    fn own(at: Node) -> Self {
        Self {
            at: At::Element(at),
            side: Side::Own,
        }
    }

    /// The control that has the focus.
    fn read(window: &Window, widgets: &Widgets) -> Option<Self> {
        let focus = GtkWindowExt::focus(window)?;
        let around: Vec<_> = std::iter::successors(Some(focus), |w| w.parent()).collect();
        let depth = |n: &Native| around.iter().position(|w| *w == n.widget);
        let held = widgets.iter();
        let held = held.filter_map(|(t, n)| Some((depth(n)?, node(*t))));
        Some(Self::own(held.min()?.1))
    }

    /// The same place once the frame of `controls` is shown. `old` is what the window shows now.
    fn follow(self, old: &Widgets, controls: &[Control], roots: &Roots) -> Option<Self> {
        let At::Element(at) = self.at else {
            return Some(self);
        };
        let live = |at: Node| controls.iter().any(|c| node(c.target) == at);
        if live(at) {
            return Some(self);
        }
        let nodes = mounted(old);
        let left = |w: &Widget| nodes.get(w).map(|(t, _)| node(*t)).filter(|at| live(*at));
        let mut widget = widget(old, at)?.clone();
        loop {
            let mut before = std::iter::successors(widget.prev_sibling(), |w| w.prev_sibling());
            if let Some(at) = before.find_map(|w| left(&w)) {
                let (at, side) = (At::Element(at), Side::After);
                return Some(Self { at, side });
            }
            widget = widget.parent()?;
            let root = |root: &Option<Fixed>| root.as_ref().is_some_and(|root| widget == *root);
            let around = left(&widget).map(At::Element);
            if let Some(at) = around.or_else(|| roots.iter().position(root).map(At::Root)) {
                let side = Side::Inside;
                return Some(Self { at, side });
            }
        }
    }

    /// Whether the control that had the focus has left the page.
    pub(super) fn vacant(&self) -> bool {
        self.side != Side::Own
    }
}

fn widget(widgets: &Widgets, at: Node) -> Option<&Widget> {
    let mut shown = widgets.iter();
    Some(&shown.find(|(t, _)| node(**t) == at)?.1.widget)
}

/// The same place beside or in a widget that GTK searches. It passes over one that is off.
fn searched(mut widget: Widget, mut side: Side) -> Option<(Widget, Side)> {
    while !widget.is_sensitive() || !widget.is_visible() {
        let mut before = std::iter::successors(widget.prev_sibling(), |w| w.prev_sibling());
        (widget, side) = match before.find(|w| w.is_sensitive() && w.is_visible()) {
            Some(before) => (before, Side::After),
            None => (widget.parent()?, Side::Inside),
        };
    }
    Some((widget, side))
}

#[derive(Default)]
pub(super) struct Places {
    /// What had the focus when the dialog opened, and the toolbar or grid around it.
    opener: Option<(Place, Option<Node>)>,
    /// While nothing has the focus: where Tab starts.
    start: Option<(Place, glib::WeakRef<Widget>)>,
}

impl Groups {
    /// A dialog opens and takes the focus. A list that paints its rows
    /// itself names the `row` that had it.
    pub(super) fn cover(&self, window: &Window, widgets: &Widgets, row: Option<Target>) {
        let mut places = self.places.borrow_mut();
        let start = places.as_mut().and_then(|places| places.start.take());
        let row = row.map(|t| Place::own(node(t)));
        let place = row.or_else(|| Place::read(window, widgets));
        let place = place.or(start.map(|(place, _)| place));
        if let Some(place) = place {
            let group = match place.at {
                At::Element(at) => self.group_left_at(at),
                At::Root(_) => None,
            };
            places.get_or_insert_default().opener = Some((place, group));
        }
    }

    /// Before the widgets change, follow each place to the next frame. Returns that of the focus,
    /// which `focused` has if it is known.
    pub(super) fn hold_places(
        &self,
        window: &Window,
        focused: Option<Target>,
        old: &Widgets,
        controls: &[Control],
        roots: &Roots,
    ) -> Option<Place> {
        if let Some(places) = self.places.borrow_mut().as_mut() {
            let opener = places.opener.take();
            places.opener =
                opener.and_then(|(p, group)| Some((p.follow(old, controls, roots)?, group)));
            let start = places.start.take();
            places.start = start.and_then(|(p, w)| Some((p.follow(old, controls, roots)?, w)));
        }
        let place = focused.map(|t| Place::own(node(t)));
        let place = place.or_else(|| Place::read(window, old))?;
        place.follow(old, controls, roots)
    }

    /// The neighbour that takes the place of a dialog's opener in its toolbar or grid.
    pub(super) fn neighbour(&self) -> Option<Widget> {
        let (_, group) = self.places.borrow().as_ref()?.opener?;
        self.last_of(group?)
    }

    pub(super) fn starts(&self) -> bool {
        let places = self.places.borrow();
        places.as_ref().is_some_and(|places| places.start.is_some())
    }

    /// The focus has moved, so Tab starts from it.
    pub(super) fn restart(&self) {
        if let Some(places) = self.places.borrow_mut().as_mut() {
            places.start = None;
        }
    }

    /// Where GTK's own search goes on when nothing has the focus.
    pub(super) fn lead(&self, window: &Window, direction: DirectionType) -> Option<Lead> {
        let start = self.places.borrow_mut().as_mut()?.start.take();
        let (place, widget) = start.filter(|_| GtkWindowExt::focus(window).is_none())?;
        let (widget, side) = searched(widget.upgrade()?, place.side)?;
        let forward = direction == DirectionType::TabForward;
        let passed = match side {
            Side::Own => true,
            Side::After => forward,
            Side::Inside => !forward,
        };
        Some(Lead { widget, passed })
    }
}

pub(super) struct Lead {
    widget: Widget,
    /// The search first passes over the widget: it lies on the other side of the place.
    passed: bool,
}

impl Lead {
    /// GTK searches on from the child that each container names as its last focus.
    pub(super) fn search(&self, window: &Window, direction: DirectionType) {
        let around = || std::iter::successors(Some(self.widget.clone()), |w| w.parent());
        around()
            .zip(around().skip(1))
            .for_each(|(child, parent)| parent.set_focus_child(Some(&child)));
        let off = self.passed && self.widget.can_focus();
        if off {
            self.widget.set_can_focus(false);
        }
        let found = window.child_focus(direction);
        if off {
            self.widget.set_can_focus(true);
        }
        if !found {
            // Around the ends of the window, the search can reach the widget too.
            around().for_each(|w| w.set_focus_child(None::<&Widget>));
            window.child_focus(direction);
        }
    }
}

impl Keys {
    /// After a frame is mounted: if its page took the focus from the control at `focus`, or a
    /// dialog could not return it, Tab starts at that place.
    pub(super) fn settle_places(
        &mut self,
        window: &Window,
        widgets: &Widgets,
        roots: &Roots,
        focus: Option<Place>,
        closed: bool,
    ) {
        let mut places = self.groups.places.borrow_mut();
        let opener = places.as_mut().filter(|_| closed);
        let opener = opener.and_then(|places| Some(places.opener.take()?.0));
        let start = places.as_mut().and_then(|places| places.start.take());
        let focused = GtkWindowExt::focus(window);
        // GTK leaves the focus on a control of the dialog that has closed, and takes it from one
        // that is turned off only when it draws.
        let lost = |w: &Widget| closed && !w.is_mapped() || !w.is_sensitive();
        if focused.as_ref().is_some_and(lost) {
            drop(places);
            GtkWindowExt::set_focus(window, None::<&Widget>);
            places = self.groups.places.borrow_mut();
        } else if focused.is_some() {
            return;
        }
        let place = opener.or(focus).or(start.map(|(place, _)| place));
        let shown = place.and_then(|place| {
            let widget = match place.at {
                At::Element(at) => widget(widgets, at)?,
                At::Root(at) => roots[at].as_ref()?.upcast_ref(),
            };
            Some((place, widget))
        });
        // An action that calls `blur()` leaves no place.
        let kept = |(place, w): &(Place, &Widget)| place.vacant() || native::stop(w).is_none();
        let Some((place, widget)) = shown.filter(kept) else {
            return;
        };
        places.get_or_insert_default().start = Some((place, widget.downgrade()));
        drop(places);
        self.wire(window);
    }
}
