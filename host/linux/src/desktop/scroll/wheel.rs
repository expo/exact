//! Which scroller takes a turn of the wheel or a swipe of a touchpad.
//!
//! GTK gives it to the innermost scroller with a scroll bar on either axis, also when that one
//! cannot move the way of the turn. Here it goes to the innermost scroller that can, or to one that
//! contains it (`overscroll-behavior`), and stays there until the gesture ends. GTK still moves
//! that scroller, with its own momentum. The wheel controllers of the others are off meanwhile.
use super::*;
use gtk4::{EventControllerScroll, EventControllerScrollFlags, PropagationPhase};

/// The longest pause within the turns of a wheel, which does not say when it stops, and how far
/// the pointer may move meanwhile. Both are Chromium's (`MouseWheelPhaseHandler`).
pub(in crate::desktop) const PAUSE: u32 = 500;
pub(in crate::desktop) const SLOP: f64 = 10.;

/// One step of a wheel or of a swipe.
#[derive(Clone, Copy)]
pub(super) struct Step {
    pub across: bool,
    /// Toward greater offsets.
    pub forward: bool,
    /// A touchpad says when its swipe ends.
    pub swipe: bool,
    pub at: (f64, f64),
    /// In milliseconds. It can wrap.
    pub time: u32,
    pub modifiers: gdk::ModifierType,
}

struct Gesture {
    port: glib::WeakRef<ScrolledWindow>,
    first: Step,
    /// When its last step came.
    time: u32,
    /// Whether the scroller could move at the first step.
    moves: bool,
}

impl Gesture {
    fn goes_on(&self, next: &Step) -> bool {
        let first = &self.first;
        let near = (next.at.0 - first.at.0).hypot(next.at.1 - first.at.1) < SLOP;
        let pause = next.time.wrapping_sub(self.time);
        near && next.swipe == first.swipe
            && (next.swipe || next.modifiers == first.modifiers && pause < PAUSE)
            // A gesture that has moved nothing can still turn to another scroller.
            && (self.moves || (next.across, next.forward) == (first.across, first.forward))
    }
}

#[derive(Default)]
pub(super) struct Router {
    gesture: Option<Gesture>,
    /// The controllers that are off, and the phase that each had.
    off: Vec<(glib::WeakRef<EventControllerScroll>, PropagationPhase)>,
}

impl Router {
    /// Choose the scroller for a step over `ports`, innermost first.
    pub fn step(&mut self, ports: &[ScrolledWindow], step: Step) {
        let going = self.gesture.take().filter(|g| g.goes_on(&step));
        let held = going.and_then(|g| Some((g.port.upgrade().filter(|p| ports.contains(p))?, g)));
        let begins = held.is_none();
        let (port, gesture) = match held {
            Some((port, gesture)) => (port, gesture),
            None => {
                self.end();
                let Some((port, moves)) = choose(ports, step.across, step.forward) else {
                    return;
                };
                let gesture = Gesture {
                    port: port.downgrade(),
                    first: step,
                    time: step.time,
                    moves,
                };
                (port.clone(), gesture)
            }
        };
        self.gesture = Some(Gesture {
            time: step.time,
            ..gesture
        });
        // The page can bring another scroller under the pointer during the gesture.
        for other in ports.iter().filter(|other| **other != port) {
            if begins {
                end_fling(other);
            }
            self.turn_off(other);
        }
    }

    /// The gesture is over. GTK then gives the end of a swipe to every scroller under it.
    pub fn end(&mut self) {
        self.gesture = None;
        for (wheel, phase) in self.off.drain(..) {
            if let Some(wheel) = wheel.upgrade() {
                wheel.set_propagation_phase(phase);
            }
        }
    }

    fn turn_off(&mut self, port: &ScrolledWindow) {
        for wheel in wheels(port) {
            let phase = wheel.propagation_phase();
            if phase != PropagationPhase::None {
                // Fingers that rest on a touchpad begin a swipe in every scroller under them.
                wheel.emit_by_name::<()>("scroll-end", &[]);
                wheel.set_propagation_phase(PropagationPhase::None);
                self.off.push((wheel.downgrade(), phase));
            }
        }
    }
}

/// The controllers with which GTK scrolls a port.
pub(super) fn wheels(port: &ScrolledWindow) -> impl Iterator<Item = EventControllerScroll> {
    let all = port.observe_controllers();
    let all: Vec<_> = all.iter::<glib::Object>().flatten().collect();
    all.into_iter()
        .filter_map(|c| c.downcast::<EventControllerScroll>().ok())
        .filter(|c| c.flags().contains(EventControllerScrollFlags::KINETIC))
}

/// The room of a port on one axis, before and after its offset.
fn room(port: &ScrolledWindow, across: bool) -> [f64; 2] {
    let (axis, policy) = if across {
        (port.hadjustment(), port.policy().0)
    } else {
        (port.vadjustment(), port.policy().1)
    };
    if policy == gtk4::PolicyType::Never {
        return [0.; 2];
    }
    let end = axis.upper() - axis.page_size();
    [axis.value() - axis.lower(), end - axis.value()]
}

/// The scroller for a gesture, and whether it can move. If none can, it is the innermost with
/// content beyond its port, which then shows GTK's mark at its edge.
fn choose(
    ports: &[ScrolledWindow],
    across: bool,
    forward: bool,
) -> Option<(&ScrolledWindow, bool)> {
    for port in ports {
        if room(port, across)[usize::from(forward)] >= 0.5 {
            return Some((port, true));
        }
        if !across && contains(port) {
            return Some((port, false));
        }
    }
    let long = |port: &&ScrolledWindow| room(port, across).iter().sum::<f64>() >= 0.5;
    let port = ports.iter().find(long).or(ports.first())?;
    Some((port, false))
}

/// Whether the port keeps vertical gestures from the scrollers around it.
fn contains(port: &ScrolledWindow) -> bool {
    let document = port
        .child()
        .and_downcast::<Viewport>()
        .and_then(|v| v.child());
    let layer = document
        .and_then(|d| d.first_child())
        .and_downcast::<Layer>();
    layer.is_some_and(|layer| layer.imp().rows.contains.get())
}

/// Where the pointer is on the surface of a scroll event, which does not say so itself, and the
/// scrollers there, innermost first. The page behind a popup is not one of them.
fn ports_under(event: &gdk::Event) -> Option<((f64, f64), Vec<ScrolledWindow>)> {
    let surface = event.surface()?;
    let (x, y, _) = surface.device_position(&event.device()?.seat().pointer()?)?;
    let native = gtk4::Native::for_surface(&surface)?;
    let (left, top) = native.surface_transform();
    let hit = native.pick(x - left, y - top, gtk4::PickFlags::DEFAULT)?;
    let around = std::iter::successors(Some(hit), |widget| {
        widget.parent().filter(|_| !widget.is::<gtk4::Native>())
    });
    let ports = around.filter_map(|w| w.downcast().ok()).collect();
    Some(((x, y), ports))
}

/// Route the wheel and the touchpad within a window.
pub(in crate::desktop) fn route(window: &Window) {
    let wheel = EventControllerScroll::new(EventControllerScrollFlags::BOTH_AXES);
    wheel.set_propagation_phase(PropagationPhase::Capture);
    let router = Rc::new(RefCell::new(Router::default()));
    let ended = router.clone();
    wheel.connect_scroll_end(move |_| ended.borrow_mut().end());
    wheel.connect_scroll(move |wheel, dx, dy| {
        let event = wheel.current_event();
        if let Some((event, (at, ports))) = event.and_then(|e| Some((e.clone(), ports_under(&e)?)))
        {
            let modifiers = event.modifier_state() & gtk4::accelerator_get_default_mod_mask();
            // GTK swaps the axes of a turn with Shift.
            let across = (dx.abs() > dy.abs()) != modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            let by = if dx.abs() > dy.abs() { dx } else { dy };
            let scroll = event.downcast_ref::<gdk::ScrollEvent>();
            let step = Step {
                across,
                forward: by > 0.,
                swipe: scroll.is_some_and(|e| e.direction() == gdk::ScrollDirection::Smooth),
                at,
                time: event.time(),
                modifiers,
            };
            router.borrow_mut().step(&ports, step);
        }
        glib::Propagation::Proceed
    });
    window.add_controller(wheel);
}
