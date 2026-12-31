//! The box of a spinbutton that the app draws itself. GTK gives AT-SPI the Value interface of a widget
//! only when its class implements `GtkAccessibleRange`, so only these boxes have such a class.
use super::*;
use exact_core_engine::SpinFacts;
use gtk4::{AccessibleProperty, AccessibleRange};

pub(super) fn facts(c: &Control) -> Option<&SpinFacts> {
    let facts = c.meta.widget.as_ref()?.spin.as_deref();
    facts.filter(|_| c.role == Role::Spinbutton && c.kind == Kind::Box)
}

/// Whether a box can stay the widget of a control that has such a value or has none.
pub(super) fn fits(w: &Widget, c: &Control) -> bool {
    !w.is::<Group>() || w.is::<AccessibleRange>() == facts(c).is_some()
}

/// Assistive technology sets a value, and the app gets its arrow keys.
#[derive(Default)]
struct Ask(std::cell::OnceCell<(Target, Sender<Action>)>);

impl Ask {
    fn send(&self, widget: &Widget, value: f64) -> bool {
        let asks = value.is_finite() && widget.is_sensitive();
        let ask = self.0.get().filter(|_| asks);
        ask.is_some_and(|(target, tx)| tx.send(Action::Spin(*target, value)).is_ok())
    }
}

macro_rules! spins {
    ($spin:ident, $data:ident, $name:literal, $parent:ty $(, $around:ty)*) => {
        glib::wrapper! {
            struct $spin(ObjectSubclass<$data>)
                @extends $parent, $($around,)* Fixed, Widget,
                @implements gtk4::Accessible, AccessibleRange, gtk4::Buildable, gtk4::ConstraintTarget;
        }

        #[derive(Default)]
        struct $data(Ask);

        #[glib::object_subclass]
        impl ObjectSubclass for $data {
            const NAME: &'static str = $name;
            type Type = $spin;
            type ParentType = $parent;
            type Interfaces = (AccessibleRange,);
        }

        impl ObjectImpl for $data {}
        impl WidgetImpl for $data {}
        impl FixedImpl for $data {}
        impl AccessibleImpl for $data {}
        impl AccessibleRangeImpl for $data {
            fn set_current_value(&self, value: f64) -> bool {
                self.0.send(self.obj().upcast_ref(), value)
            }
        }
    };
}

spins!(Spin, SpinData, "ExactDesktopSpin", Group);
spins!(
    FadingSpin,
    FadingSpinData,
    "ExactDesktopFadingSpin",
    fading::Fading,
    Group
);
spins!(
    RowSpin,
    RowSpinData,
    "ExactDesktopRowSpin",
    lined::Row,
    Group
);
spins!(
    FadingRowSpin,
    FadingRowSpinData,
    "ExactDesktopFadingRowSpin",
    lined::FadingRow,
    lined::Row,
    Group
);

pub(super) fn new(c: &Control, tx: &Sender<Action>) -> Widget {
    macro_rules! mount {
        ($spin:ty) => {{
            let spin: $spin = glib::Object::new();
            let _ = spin.imp().0 .0.set((c.target, tx.clone()));
            spin.upcast()
        }};
    }
    match (c.row.is_some(), c.fades) {
        (false, false) => mount!(Spin),
        (false, true) => mount!(FadingSpin),
        (true, false) => mount!(RowSpin),
        (true, true) => mount!(FadingRowSpin),
    }
}

pub(super) fn show(w: &Widget, spin: Option<&SpinFacts>) {
    let Some(spin) = spin.filter(|_| w.is::<AccessibleRange>()) else {
        return;
    };
    // The bridge says 0 for a limit that is not set, which would be a limit.
    let limits = [
        Property::ValueMin(spin.min.unwrap_or(f64::MIN)),
        Property::ValueMax(spin.max.unwrap_or(f64::MAX)),
        Property::ValueText(&spin.words()),
    ];
    w.update_property(&limits);
    match spin.now {
        Some(now) => w.update_property(&[Property::ValueNow(now)]),
        None => w.reset_property(AccessibleProperty::ValueNow),
    }
}
