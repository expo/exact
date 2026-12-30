//! When the pointer comes over an element and leaves it. A browser counts everything written in
//! the element, also a fixed box drawn away from it. GTK tells a widget only of what it holds, so
//! such an element has a watch on each widget.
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
}

/// Count the pointer over `widget` for each of `elements`, from the innermost outward. `crossed`
/// gets the place of an element in them with the widget that the pointer came over, or `None` once
/// it is over no widget of the element.
pub(in crate::desktop) fn watch(
    widget: &Widget,
    elements: Vec<Rc<Crossing>>,
    crossed: impl Fn(usize, Option<&Widget>) + 'static,
) {
    let motion = EventControllerMotion::new();
    elements.iter().for_each(|element| element.add(&motion));
    let watch = Rc::new((elements, crossed));
    let enters = watch.clone();
    motion.connect_enter(move |motion, _, _| {
        let (elements, crossed) = &*enters;
        for (i, element) in elements.iter().enumerate().rev() {
            if !element.inside.replace(true) {
                crossed(i, motion.widget().as_ref());
            }
        }
    });
    motion.connect_leave(move |_| {
        let watch = watch.clone();
        // GTK tells the widget that the pointer leaves before the one that it comes over.
        let settles = async move {
            let (elements, crossed) = &*watch;
            for (i, element) in elements.iter().enumerate() {
                if !element.held() && element.inside.replace(false) {
                    crossed(i, None);
                }
            }
        };
        glib::MainContext::default().spawn_local_with_priority(glib::Priority::HIGH, settles);
    });
    widget.add_controller(motion);
}

/// Tell each of `targets` when the pointer comes over it and leaves it. `shown` finds the widget of
/// a target from the one that the pointer came over.
pub(super) fn watch_hover(
    widget: &Widget,
    targets: Vec<(Target, Rc<Crossing>)>,
    shown: impl Fn(&Widget, Target) -> Option<Widget> + 'static,
    tx: Sender<Action>,
) {
    let (targets, elements): (Vec<_>, _) = targets.into_iter().unzip();
    watch(widget, elements, move |i, entered| {
        let bounds = entered.map(|widget| {
            let r = aim::bounds(&shown(widget, targets[i])?)?;
            Some([r.x(), r.y(), r.width(), r.height()])
        });
        if bounds != Some(None) {
            let _ = tx.send(Action::Hover(targets[i], bounds.flatten()));
        }
    });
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
    #[cfg(feature = "commands")]
    pub trails: Shared<contacts::Trail>,
}
