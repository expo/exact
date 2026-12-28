//! `pointerdown`, `pointermove`, `pointerup` and `pointercancel` of an element. The innermost
//! element that hears one of them keeps a press until its end (LLP 1231.000).
use super::*;
use exact_core_engine::PointerHandlers;
use exact_engine_api::{Contact, ContactEdge, PointerType};
use gtk4::{EventSequenceState::Denied, GestureDrag, ScrolledWindow};

/// How far the pointer moves before a press becomes a drag, in layout pixels.
const DRAG: f64 = 4.;
/// How far a finger moves in a scroller before the scroller takes it.
const PAN: f64 = 8.;
/// Names the controllers that make a widget the innermost one.
const NAME: &str = "exact-contacts";

/// The last place that an element heard of.
#[derive(Default)]
pub(super) struct Trail(Cell<Option<[f32; 2]>>);

impl Trail {
    pub fn forget(&self) {
        self.0.set(None);
    }

    /// The way to a point from the last one, and from nowhere no way.
    pub fn step(&self, contact: &mut Contact) {
        let to = contact.at.client;
        let from = self.0.replace(Some(to)).unwrap_or(to);
        contact.moved = [to[0] - from[0], to[1] - from[1]];
    }
}

/// The scrollers at and around an element with `touch-action="none"`, which take no finger during its press.
struct Still(Vec<ScrolledWindow>);

impl Still {
    fn around(widget: &Widget) -> Self {
        let around = std::iter::successors(Some(widget.clone()), WidgetExt::parent);
        let scrollers = around
            .filter_map(|w| w.downcast::<ScrolledWindow>().ok())
            .filter(ScrolledWindow::is_kinetic_scrolling)
            .inspect(|scroller| scroller.set_kinetic_scrolling(false))
            .collect();
        Self(scrollers)
    }
}

impl Drop for Still {
    fn drop(&mut self) {
        for scroller in &self.0 {
            scroller.set_kinetic_scrolling(true);
        }
    }
}

struct Hold {
    contact: Contact,
    /// The innermost widget under the press.
    hit: Widget,
    dragged: bool,
    claimed: bool,
    _still: Option<Still>,
}

struct Listener {
    target: Target,
    hears: PointerHandlers,
    tx: Sender<Action>,
    held: RefCell<Option<Hold>>,
    trail: Rc<Trail>,
}

impl Listener {
    fn tell(&self, edge: ContactEdge, mut contact: Contact) {
        let moves = matches!(edge, ContactEdge::Move | ContactEdge::Over);
        let still = self.trail.0.get() == Some(contact.at.client);
        if moves && (still || !self.hears.moves) {
            return;
        }
        self.trail.step(&mut contact);
        if !matches!(edge, ContactEdge::Down | ContactEdge::Move) {
            contact.pressure = 0.;
        }
        contact.edge = edge;
        let _ = (self.tx).send(Action::Contact(self.target, Box::new(contact)));
    }

    /// Start the press, if no element or control inside takes it.
    fn press(&self, widget: &Widget, event: &gdk::Event) -> bool {
        let second = event
            .downcast_ref::<gdk::TouchEvent>()
            .is_some_and(|touch| !touch.is_emulating_pointer());
        let hit = gesture::gesture_target(widget, event).filter(|hit| {
            let inside = std::iter::successors(Some(hit.clone()), WidgetExt::parent);
            !inside.take_while(|w| w != widget).any(|w| keeps(&w))
        });
        let (false, Some(hit), Some(contact)) = (second, hit, forms::contact(widget, event)) else {
            return false;
        };
        let still = self.hears.keeps_touch && contact.pointer == PointerType::Touch;
        *self.held.borrow_mut() = Some(Hold {
            contact,
            hit,
            dragged: false,
            claimed: false,
            _still: still.then(|| Still::around(widget)),
        });
        self.trail.forget();
        self.tell(ContactEdge::Down, contact);
        true
    }

    /// Follow the pointer by its way from the press. An element with `pointermove` takes a drag
    /// from the controls and the text under it.
    fn follow(&self, gesture: &GestureDrag, event: &gdk::Event, [dx, dy]: [f64; 2]) {
        let Some(widget) = gesture.widget() else {
            return;
        };
        let Some(contact) = forms::contact(&widget, event) else {
            return;
        };
        let mut held = self.held.borrow_mut();
        let Some(hold) = held.as_mut() else { return };
        hold.contact = contact;
        hold.dragged |= dx.hypot(dy) > DRAG;
        let finger = contact.pointer == PointerType::Touch && !self.hears.keeps_touch;
        if finger && scrolls_inside(&hold.hit, &widget, [dx, dy]) {
            drop(held);
            self.end(ContactEdge::Cancel);
            gesture.set_state(Denied);
            return;
        }
        let free = !finger || !scrolls_at(&hold.hit);
        let claims = self.hears.moves && hold.dragged && free && !hold.claimed;
        hold.claimed |= claims;
        let hit = hold.hit.clone();
        // A claim ends the gestures of other widgets, whose handlers can come back here.
        drop(held);
        if claims {
            gesture::claim(gesture, &hit);
        }
        self.tell(ContactEdge::Move, contact);
    }

    /// The pointer lifted. After a drag, the button under it hears no release.
    fn release(&self, gesture: &GestureDrag, event: &gdk::Event) {
        let place = gesture.widget().and_then(|w| forms::contact(&w, event));
        let taken = self.held.borrow_mut().as_mut().and_then(|hold| {
            hold.contact = place.unwrap_or(hold.contact);
            let claims = self.hears.moves && hold.dragged && !hold.claimed;
            claims.then(|| hold.hit.clone())
        });
        if let Some(hit) = taken {
            gesture::claim(gesture, &hit);
        }
        self.end(ContactEdge::Up);
    }

    fn end(&self, edge: ContactEdge) {
        let held = self.held.take();
        if let Some(hold) = held {
            self.tell(edge, hold.contact);
        }
    }
}

/// Whether a widget inside an element keeps a press from it.
fn keeps(widget: &Widget) -> bool {
    let controllers = widget.observe_controllers();
    let named = controllers.iter::<glib::Object>().flatten().any(|c| {
        let name = c.downcast_ref::<gtk4::EventController>();
        name.and_then(|c| c.name()).as_deref() == Some(NAME)
    });
    named || widget.type_().name().starts_with("WebKit")
}

fn room(scroller: &ScrolledWindow) -> [bool; 2] {
    let [across, down] = scroller.policy().into();
    [
        (across, scroller.hadjustment()),
        (down, scroller.vadjustment()),
    ]
    .map(|(policy, axis)| {
        policy != gtk4::PolicyType::Never && axis.upper() - axis.lower() > axis.page_size()
    })
}

/// Whether a scroller around the press can take its finger.
fn scrolls_at(hit: &Widget) -> bool {
    std::iter::successors(Some(hit.clone()), WidgetExt::parent)
        .filter_map(|w| w.downcast::<ScrolledWindow>().ok())
        .any(|scroller| room(&scroller) != [false; 2])
}

/// Whether a scroller between the press and the element scrolls along this way. GTK tells only
/// the widgets inside a scroller that it took the finger.
fn scrolls_inside(hit: &Widget, widget: &Widget, [dx, dy]: [f64; 2]) -> bool {
    let along = usize::from(dy.abs() > dx.abs());
    if dx.abs().max(dy.abs()) <= PAN {
        return false;
    }
    let outside = widget.parent();
    std::iter::successors(Some(hit.clone()), WidgetExt::parent)
        .take_while(|w| Some(w) != outside.as_ref())
        .filter_map(|w| w.downcast::<ScrolledWindow>().ok())
        .any(|scroller| room(&scroller)[along])
}

/// Tell `target` of the pointer over its widget. A slider tells its own presses, and shares the
/// trail of them.
pub(super) fn attach(
    widget: &Widget,
    target: Target,
    hears: PointerHandlers,
    slider: Option<Rc<Trail>>,
    tx: Sender<Action>,
) {
    let tells_presses = slider.is_some();
    let listener = Rc::new(Listener {
        target,
        hears,
        tx,
        held: RefCell::default(),
        trail: slider.unwrap_or_default(),
    });
    if hears.moves {
        hover(widget, listener.clone());
    }
    if tells_presses {
        return;
    }
    let gesture = GestureDrag::new();
    gesture.set_name(Some(NAME));
    gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let to = listener.clone();
    gesture.connect_drag_begin(move |gesture, _, _| {
        let (widget, event) = (gesture.widget(), gesture.current_event());
        if !widget
            .zip(event)
            .is_some_and(|(widget, event)| to.press(&widget, &event))
        {
            gesture.set_state(Denied);
        }
    });
    let to = listener.clone();
    gesture.connect_drag_update(move |gesture, dx, dy| {
        if let Some(event) = gesture.current_event() {
            to.follow(gesture, &event, [dx, dy]);
        }
    });
    let to = listener.clone();
    gesture.connect_cancel(move |_, _| to.end(ContactEdge::Cancel));
    gesture.connect_drag_end(move |gesture, _, _| {
        use gdk::EventType::{ButtonRelease, TouchEnd};
        match gesture.current_event() {
            Some(event) if matches!(event.event_type(), ButtonRelease | TouchEnd) => {
                listener.release(gesture, &event);
            }
            _ => listener.end(ContactEdge::Cancel),
        }
    });
    widget.add_controller(gesture);
}

/// Follow a pointer with no button down. The innermost element keeps each move.
fn hover(widget: &Widget, listener: Rc<Listener>) {
    let enters = gtk4::EventControllerMotion::new();
    let to = listener.clone();
    enters.connect_enter(move |_, _, _| to.trail.forget());
    widget.add_controller(enters);
    let events = gtk4::EventControllerLegacy::new();
    events.connect_event(move |events, event| {
        use gdk::ModifierType as M;
        let buttons =
            M::BUTTON1_MASK | M::BUTTON2_MASK | M::BUTTON3_MASK | M::BUTTON4_MASK | M::BUTTON5_MASK;
        if event.event_type() != gdk::EventType::MotionNotify
            || event.modifier_state().intersects(buttons)
        {
            return glib::Propagation::Proceed;
        }
        let widget = events.widget();
        if let Some(contact) = widget.and_then(|w| forms::contact(&w, event)) {
            listener.tell(ContactEdge::Over, contact);
        }
        glib::Propagation::Stop
    });
    widget.add_controller(events);
}

#[cfg(test)]
#[path = "contacts_tests.rs"]
mod tests;
