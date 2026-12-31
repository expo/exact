//! A button with `aria-actions`. GTK tells AT-SPI of the click of a `GtkButton` and of nothing else, so
//! this widget speaks for the button that it holds, as a `GtkEntry` does for its `GtkText`. The button
//! has the pointer, the keys and the focus.
use super::*;

const CLICK: &str = "click";

glib::wrapper! {
    struct Acting(ObjectSubclass<ActingData>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

#[derive(Default)]
struct ActingData(std::cell::OnceCell<Button>);

#[glib::object_subclass]
impl ObjectSubclass for ActingData {
    const NAME: &'static str = "ExactDesktopActing";
    type Type = Acting;
    type ParentType = Widget;
    type Interfaces = (gtk4::Accessible,);

    fn class_init(class: &mut Self::Class) {
        class.set_layout_manager_type::<gtk4::BinLayout>();
        class.set_accessible_role(Ar::Button);
        // The name that GTK gives the click of a button. Screen readers look for it.
        class.install_action(CLICK, None, |acting, _, _| {
            acting.imp().button().activate();
        });
    }
}

impl ActingData {
    fn button(&self) -> &Button {
        self.0.get().expect("an acting widget holds its button")
    }
}

impl ObjectImpl for ActingData {
    fn dispose(&self) {
        if let Some(button) = self.0.get() {
            button.unparent();
        }
    }
}

impl WidgetImpl for ActingData {
    fn grab_focus(&self) -> bool {
        self.button().grab_focus()
    }
}

impl AccessibleImpl for ActingData {
    // GTK passes a change of the button's focus on to the widget around it.
    fn platform_state(&self, state: gtk4::AccessiblePlatformState) -> bool {
        self.button().platform_state(state)
    }

    fn first_accessible_child(&self) -> Option<gtk4::Accessible> {
        self.button().first_accessible_child()
    }
}

pub(super) fn new(button: Button) -> Widget {
    button.set_accessible_role(Ar::None);
    let acting: Acting = glib::Object::new();
    button.set_parent(&acting);
    let _ = acting.imp().0.set(button);
    acting.upcast()
}

/// Whether a widget can stay that of a control that has `aria-actions` or has none.
pub(super) fn fits(w: &Widget, c: &Control) -> bool {
    w.is::<Acting>() == c.acts
}

/// The button that a control's widget is or holds.
pub(in crate::desktop) fn button(widget: &Widget) -> Option<&Button> {
    let held = || Some(widget.downcast_ref::<Acting>()?.imp().button());
    widget.downcast_ref().or_else(held)
}

/// The widget that draws a control and takes its focus.
pub(in crate::desktop) fn front(widget: &Widget) -> &Widget {
    button(widget).map_or(widget, |button| button.upcast_ref())
}
