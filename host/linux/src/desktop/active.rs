//! The element that is active while another keeps the focus, as `aria-activedescendant` names it
//! (LLP 1166.001).
use super::*;
use glib::translate::{IntoGlib, ToGlibPtr};
use gtk4::subclass::prelude::*;
use gtk4::{accessible::Relation, ffi, Accessible, AccessibleRelation};
use gtk4::{AccessibleAnnouncementPriority as Priority, AccessiblePlatformState as Platform};
use std::cell::OnceCell;

/// What a shown element with the focus says of others.
pub(super) struct Active {
    pub owner: Target,
    /// The active element, and what a screen reader calls it.
    pub option: Option<(Target, String)>,
    /// What `aria-controls` names, such as the list of the options.
    pub controls: Vec<Target>,
}

pub(super) fn read(
    surface: &backend::Surface<'_>,
    controls: &[Control],
    modal: bool,
) -> Vec<Active> {
    let scene = surface.view.snapshot;
    // What a dialog covers keeps its widget.
    let shown = controls.iter().filter(|c| !c.hidden && c.modal == modal);
    let places: HashMap<_, _> = shown.map(|c| (c.target.node, c)).collect();
    let nodes = controls.iter().map(|c| c.target.node);
    let nodes = nodes.filter(|node| places.contains_key(node));
    let named = (surface.view.companion).active_descendants(scene, nodes);
    let read = |named: exact_core_engine::ActiveDescendant| Active {
        owner: places[&named.owner].target,
        option: named.active.and_then(|node| {
            let c = places.get(&node)?;
            let own = if c.name.is_empty() { &c.title } else { &c.name };
            let name = match own.trim() {
                "" => crate::paint::label(scene, node),
                own => own.to_owned(),
            };
            Some((c.target, name))
        }),
        controls: (named.controls.iter())
            .filter_map(|node| Some(places.get(node)?.target))
            .collect(),
    };
    named.into_iter().map(read).collect()
}

/// On the widget of an active element: the part of the other widget that keeps the focus.
#[derive(Default)]
pub(super) struct Mark(OnceCell<glib::WeakRef<Widget>>);

impl Mark {
    fn set(&self, keeper: Option<&Widget>) {
        if keeper.is_some() || self.0.get().is_some() {
            self.0.get_or_init(Default::default).set(keeper);
        }
    }

    pub fn focused(&self) -> bool {
        let keeper = self.0.get().and_then(|keeper| keeper.upgrade());
        keeper.is_some_and(|keeper| keeper.has_focus())
    }
}

/// GTK asks a widget whether assistive technology finds the focus on it.
macro_rules! marked {
    ($data:ident) => {
        impl AccessibleImpl for $data {
            fn platform_state(&self, state: gtk4::AccessiblePlatformState) -> bool {
                self.parent_platform_state(state)
                    || state == gtk4::AccessiblePlatformState::Focused && self.mark.focused()
            }
        }
    };
}
pub(super) use marked;

struct Held {
    owner: Target,
    widget: glib::WeakRef<Widget>,
    keeper: glib::WeakRef<Widget>,
    option: Rc<RefCell<Option<Named>>>,
    lists: Vec<glib::WeakRef<Widget>>,
    entered: Option<glib::SignalHandlerId>,
}

struct Named {
    target: Target,
    /// What a screen reader reads of the keeper. GTK drops a message from the text in a field.
    from: glib::WeakRef<Widget>,
    widget: glib::WeakRef<Widget>,
    name: String,
}

#[derive(Default)]
pub(super) struct Shown(Vec<Held>);

impl Shown {
    pub fn show(&mut self, next: Vec<Active>, widgets: &Widgets) {
        let mut old = std::mem::take(&mut self.0);
        for Active {
            owner,
            option,
            controls,
        } in next
        {
            let Some(native) = widgets.get(&owner) else {
                continue;
            };
            let at = old.iter().position(|held| held.is(owner, &native.widget));
            let held = at.map(|at| old.swap_remove(at));
            let mut held = held.unwrap_or_else(|| Held::new(owner, &native.widget));
            let lists = controls.iter().filter_map(|list| widgets.get(list));
            let lists: Vec<Widget> = lists.map(|n| native::spoken(&n.widget)).collect();
            let spoken = native::spoken(&native.widget);
            held.control(&spoken, lists);
            held.turn(option.map(|(target, name)| Named {
                target,
                from: spoken.downgrade(),
                widget: match widgets.get(&target) {
                    Some(native) => native.widget.downgrade(),
                    None => glib::WeakRef::new(),
                },
                name,
            }));
            self.0.push(held);
        }
        old.iter().for_each(Held::leave);
    }
}

impl Held {
    fn new(owner: Target, widget: &Widget) -> Self {
        let keeper = native::keeper(widget);
        let option = Rc::<RefCell<Option<Named>>>::default();
        let current = option.clone();
        // GTK has told of the keeper's own focus by now.
        let entered = keeper.connect_has_focus_notify(move |keeper| {
            if let Some(option) = &*current.borrow() {
                option.tell(keeper);
            }
        });
        Self {
            owner,
            widget: widget.downgrade(),
            keeper: keeper.downgrade(),
            option,
            lists: Vec::new(),
            entered: Some(entered),
        }
    }

    fn is(&self, owner: Target, widget: &Widget) -> bool {
        self.owner == owner && self.widget.upgrade().as_ref() == Some(widget)
    }

    /// Set the lists anew only when they change. GTK 4.18 keeps an entry on a list for each time
    /// that it is set, until the relation is reset.
    fn control(&mut self, spoken: &Widget, lists: Vec<Widget>) {
        let old = self.lists.iter().map(|list| list.upgrade());
        if old.eq(lists.iter().cloned().map(Some)) {
            return;
        }
        spoken.reset_relation(AccessibleRelation::Controls);
        if !lists.is_empty() {
            let lists: Vec<&Accessible> = lists.iter().map(|w| w.upcast_ref()).collect();
            spoken.update_relation(&[Relation::Controls(&lists)]);
        }
        self.lists = lists.iter().map(|list| list.downgrade()).collect();
    }

    fn turn(&self, next: Option<Named>) {
        let (Some(widget), Some(keeper)) = (self.widget.upgrade(), self.keeper.upgrade()) else {
            return;
        };
        let same = |old: &Named, new: &Named| {
            old.target == new.target && old.widget.upgrade() == new.widget.upgrade()
        };
        // A field that gets or loses the focus tells of its option then.
        let focused = keeper.has_focus();
        let mut held = self.option.borrow_mut();
        let old = match (held.take(), &next) {
            (Some(old), Some(new)) if same(&old, new) => {
                if focused && old.name != new.name {
                    new.tell(&keeper);
                }
                *held = next;
                return;
            }
            (old, _) => old,
        };
        if old.is_none() && next.is_none() {
            return;
        }
        let spoken = native::spoken(&widget);
        if let Some(old) = old.and_then(|old| old.widget.upgrade()) {
            mark(&old, None);
            if focused {
                focus_changed(&old);
            }
        }
        match &next {
            Some(new) => {
                if let Some(option) = new.widget.upgrade() {
                    mark(&option, Some(&keeper));
                    let option = native::spoken(&option);
                    spoken.update_relation(&[Relation::ActiveDescendant(option.upcast_ref())]);
                }
                if focused {
                    new.tell(&keeper);
                }
            }
            None => {
                spoken.reset_relation(AccessibleRelation::ActiveDescendant);
                if focused {
                    focus_changed(&spoken);
                }
            }
        }
        *held = next;
    }

    fn leave(&self) {
        self.turn(None);
        if let Some(widget) = self.widget.upgrade() {
            native::spoken(&widget).reset_relation(AccessibleRelation::Controls);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some((keeper, entered)) = self.keeper.upgrade().zip(self.entered.take()) {
            keeper.disconnect(entered);
        }
    }
}

impl Named {
    /// Tell a screen reader of this element, while `keeper` has the focus, or that it has lost it.
    fn tell(&self, keeper: &Widget) {
        let widget = self.widget.upgrade();
        let told = widget.is_some_and(|w| is_markable(&w) && focus_changed(&w));
        if told || !keeper.has_focus() || self.name.is_empty() {
            return;
        }
        if let Some(from) = self.from.upgrade() {
            // A reader says the name of an element at once when the focus comes to it.
            announce(&from, &self.name, Priority::High);
        }
    }
}

fn marker<T>(widget: &Widget, f: impl FnOnce(&Mark) -> T) -> Option<T> {
    // An aria-actions wrapper reports the focus state of the button it holds.
    native::marker(native::front(widget)).map(f)
}

fn is_markable(widget: &Widget) -> bool {
    marker(widget, |_| ()).is_some()
}

fn mark(widget: &Widget, keeper: Option<&Widget>) {
    marker(widget, |mark| mark.set(keeper));
}

/// Have GTK send AT-SPI the focus state of a widget again. Only GTK 4.18 and later can.
fn focus_changed(widget: &Widget) -> bool {
    type Update = unsafe extern "C" fn(*mut ffi::GtkAccessible, ffi::GtkAccessiblePlatformState);
    use std::ffi::{c_char, c_void};
    unsafe extern "C" {
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    // SAFETY: A null library means those that the program has loaded, and GTK is one of them.
    let found = unsafe {
        dlsym(
            std::ptr::null_mut(),
            c"gtk_accessible_update_platform_state".as_ptr(),
        )
    };
    if found.is_null() {
        return false;
    }
    // SAFETY: GTK declares this function with these arguments, and the widget is alive.
    unsafe {
        let update = std::mem::transmute::<*mut c_void, Update>(found);
        let widget: &Accessible = widget.upcast_ref();
        update(widget.to_glib_none().0, Platform::Focused.into_glib());
    }
    true
}
