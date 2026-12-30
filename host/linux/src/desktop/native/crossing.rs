//! When the pointer comes over an element and leaves it. A browser counts everything written in
//! the element, also a fixed box drawn away from it. GTK tells a widget only of what it holds, so
//! such an element has a watch on each widget. GTK does not say where a pointer goes that leaves a
//! widget, and the device can be further on than the event. The element waits for the next widget.
use super::*;
use gtk4::EventControllerMotion;
use std::rc::Weak;

/// The pointer over all the widgets of one element.
#[derive(Default)]
pub(in crate::desktop) struct Crossing {
    inside: Cell<bool>,
    watches: RefCell<Vec<glib::WeakRef<EventControllerMotion>>>,
}

impl Crossing {
    fn add(&self, watch: &EventControllerMotion) {
        let mut watches = self.watches.borrow_mut();
        watches.retain(|watch| watch.upgrade().is_some());
        watches.push(watch.downgrade());
    }

    fn held(&self) -> bool {
        let watches = self.watches.borrow();
        let mut watches = watches.iter().filter_map(|watch| watch.upgrade());
        watches.any(|watch| watch.contains_pointer())
    }

    /// Whether the pointer can go from one widget of the element to another one.
    fn several(&self) -> bool {
        let watches = self.watches.borrow();
        let watches = watches.iter().filter_map(|watch| watch.upgrade());
        watches.take(2).count() == 2
    }
}

/// What to do once GTK has told of the widgets that the pointer came over, for the elements of a
/// window whose widget it left, in that order.
#[derive(Default)]
pub(in crate::desktop) struct Leaving(RefCell<Vec<Box<dyn FnOnce()>>>);

impl Leaving {
    fn settle(&self) {
        self.0.take().into_iter().for_each(|leave| leave());
    }

    fn wait(self: &Rc<Self>, leave: impl FnOnce() + 'static) {
        let first = self.0.borrow().is_empty();
        self.0.borrow_mut().push(Box::new(leave));
        if first {
            let leaving = self.clone();
            let settles = async move { leaving.settle() };
            glib::MainContext::default().spawn_local_with_priority(glib::Priority::HIGH, settles);
        }
    }
}

/// Count the pointer over `widget` for each of `elements`, from the innermost outward. `crossed`
/// gets the place of an element in them with where the pointer came over the widget, or `None` once
/// it is over no widget of the element.
pub(in crate::desktop) fn watch(
    widget: &Widget,
    elements: Vec<Rc<Crossing>>,
    leaving: Rc<Leaving>,
    crossed: impl Fn(usize, Option<(f64, f64)>) + 'static,
) -> EventControllerMotion {
    let motion = EventControllerMotion::new();
    elements.iter().for_each(|element| element.add(&motion));
    let watch = Rc::new((elements, crossed));
    let (enters, left) = (watch.clone(), leaving.clone());
    motion.connect_enter(move |_, x, y| {
        let (elements, crossed) = &*enters;
        for (i, element) in elements.iter().enumerate().rev() {
            if !element.inside.replace(true) {
                // As in a browser, the pointer leaves an element before it enters the next one. GTK
                // enters the widgets from the outermost, so none of those to come is of an element
                // that it left.
                left.settle();
                crossed(i, Some((x, y)));
            }
        }
    });
    motion.connect_leave(move |_| {
        let (elements, crossed) = &*watch;
        for (i, element) in elements.iter().enumerate() {
            // Most elements have one widget, and wait only for one inside them.
            if element.several() || !leaving.0.borrow().is_empty() {
                let watch = watch.clone();
                leaving.wait(move || {
                    let (elements, crossed) = &*watch;
                    if !elements[i].held() && elements[i].inside.replace(false) {
                        crossed(i, None);
                    }
                });
            } else if element.inside.replace(false) {
                crossed(i, None);
            }
        }
    });
    widget.add_controller(motion.clone());
    motion
}

/// Tell each of `targets` when the pointer comes over it and leaves it, with the pointer if its
/// action takes that. `shown` finds the widget of a target from the one that the pointer came over.
pub(super) fn watch_hover(
    widget: &Widget,
    targets: Vec<((Target, bool), Rc<Crossing>)>,
    leaving: Rc<Leaving>,
    shown: impl Fn(&Widget, Target) -> Option<Widget> + 'static,
    tx: Sender<Action>,
) {
    let (targets, elements): (Vec<_>, _) = targets.into_iter().unzip();
    // Where the pointer last was on the widget, for an action that takes its record.
    let last = targets.iter().any(|(_, crosses)| *crosses);
    let last = last.then(Rc::<Cell<(f64, f64)>>::default);
    let (at, on) = (last.clone(), widget.downgrade());
    let motion = watch(widget, elements, leaving, move |i, entered| {
        let (target, crosses) = targets[i];
        let placed = || {
            let widget = on.upgrade()?;
            let r = aim::bounds(&shown(&widget, target)?)?;
            Some((widget, r))
        };
        let placed = (entered.is_some() || crosses).then(placed).flatten();
        if entered.is_some() && placed.is_none() {
            return;
        }
        let mouse = placed.as_ref().filter(|_| crosses).and_then(|(w, r)| {
            let at = entered.or(at.as_ref().map(|at| at.get()))?;
            aim::crossing(w, entered.is_some(), at, [r.x(), r.y()])
        });
        let bounds = placed.filter(|_| entered.is_some());
        let bounds = bounds.map(|(_, r)| [r.x(), r.y(), r.width(), r.height()]);
        let _ = tx.send(Action::Hover(target, bounds, mouse));
    });
    if let Some(last) = last {
        let moves = last.clone();
        motion.connect_enter(move |_, x, y| last.set((x, y)));
        motion.connect_motion(move |_, x, y| moves.set((x, y)));
    }
}

/// What the widgets of each element share.
pub(super) struct Shared<T>(RefCell<HashMap<Target, Weak<T>>>);

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<T: Default> Shared<T> {
    pub fn of(&self, target: Target) -> Rc<T> {
        let mut all = self.0.borrow_mut();
        if let Some(kept) = all.get(&target).and_then(Weak::upgrade) {
            return kept;
        }
        if all.len() == all.capacity() {
            all.retain(|_, kept| kept.strong_count() > 0);
        }
        let new = Rc::default();
        all.insert(target, Rc::downgrade(&new));
        new
    }
}

/// The pointer over the elements of a window.
#[derive(Default)]
pub(super) struct Pointer {
    pub hovers: Shared<Crossing>,
    pub leaving: Rc<Leaving>,
    #[cfg(feature = "commands")]
    pub trails: Shared<contacts::Trail>,
}
