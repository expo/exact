//! Holds the pointer for a game that looks around with it. GTK has no such call, so this asks the
//! display server on GTK's own connection, whose surface and pointer the request names. The
//! functions come from the libraries that GTK has loaded already, so an app links nothing more.
mod wayland;
mod x11;

use super::{input, Live};
use gtk4::{gdk, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_int, c_void, CStr},
    rc::{Rc, Weak},
};

unsafe extern "C" {
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// A function or a table of the libraries that the program has loaded.
fn symbol(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: The name ends with a zero. A null library asks for those of the whole program.
    let found = unsafe { dlsym(std::ptr::null_mut(), name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

/// Declares the functions of a library, and finds them all or none.
macro_rules! functions {
    ($api:ident { $($name:ident($($arg:ty),*) -> $ret:ty;)* }) => {
        #[derive(Clone, Copy)]
        #[allow(non_snake_case)]
        struct $api {
            $($name: unsafe extern "C" fn($($arg),*) -> $ret,)*
        }
        impl $api {
            fn find() -> Option<Self> {
                // SAFETY: The headers of the library declare these functions with these types.
                unsafe {
                    Some(Self {
                        $($name: std::mem::transmute::<
                            *mut c_void,
                            unsafe extern "C" fn($($arg),*) -> $ret,
                        >(symbol(
                            CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes())
                                .unwrap(),
                        )?),)*
                    })
                }
            }
        }
    };
}
use functions;

enum Server {
    X(x11::Grab),
    /// The lock stays alive here. What it hears comes by [`Live`].
    Wayland(#[expect(dead_code)] wayland::Lock),
}

/// What a canvas asks of the pointer.
#[derive(Default)]
pub(super) struct Pointer {
    /// Whether the game looks around with the pointer, which a click then takes.
    looks: Cell<bool>,
    hold: RefCell<Option<Hold>>,
    /// The code of the Escape key that gave the pointer back, until it goes up.
    escape: Cell<Option<u32>>,
}

/// The held pointer of one canvas. Dropping it lets go.
struct Hold {
    server: Server,
    view: super::View,
    root: gtk4::Widget,
    listens: gtk4::EventControllerLegacy,
    /// Whether the display has given the pointer. A Wayland compositor answers later.
    held: Cell<bool>,
    /// The buttons that are down.
    buttons: RefCell<Vec<u32>>,
}

impl Hold {
    fn begin(live: &Rc<Live>) -> Option<Self> {
        let view = live.view.upgrade()?;
        let root: gtk4::Widget = view.root()?.upcast();
        let surface = view.native()?.surface()?;
        let display = WidgetExt::display(&view);
        let pointer = display.default_seat()?.pointer()?;
        let server = if display.backend().is_x11() {
            let centre = [view.width(), view.height()].map(|side| side as f32 / 2.);
            let at = live.held.borrow().at();
            let to_centre = [centre[0] - at[0], centre[1] - at[1]];
            Server::X(x11::Grab::new(&display, &surface, &pointer, to_centre)?)
        } else if display.backend().is_wayland() {
            let live = Rc::downgrade(live);
            Server::Wayland(wayland::Lock::new(&display, &surface, &pointer, live)?)
        } else {
            return None;
        };
        // The window hears each event before its widgets do, wherever the pointer is.
        let listens = gtk4::EventControllerLegacy::new();
        listens.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(live);
        listens.connect_event(move |_, event| match weak.upgrade() {
            Some(live) => live.hears_held(event),
            None => glib::Propagation::Proceed,
        });
        root.add_controller(listens.clone());
        Some(Self {
            server,
            view,
            root,
            listens,
            held: Cell::new(false),
            buttons: RefCell::default(),
        })
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        self.root.remove_controller(&self.listens);
        self.view.set_cursor(None);
    }
}

impl Live {
    /// Hears whether its game looks around with the pointer. Each change lets go of it.
    pub(super) fn looks(&self, looks: bool) {
        self.let_pointer_go();
        self.pointer.looks.set(looks);
    }

    /// Takes the pointer after a click, if the game looks around with it. Escape and the loss of the
    /// keyboard release it, so the canvas has to have the keyboard.
    pub(super) fn take_pointer(self: &Rc<Self>) {
        let hears_keys = || self.view.upgrade().is_some_and(|view| view.has_focus());
        if !self.pointer.looks.get() || self.pointer.hold.borrow().is_some() || !hears_keys() {
            return;
        }
        let Some(hold) = Hold::begin(self) else {
            eprintln!(
                "exact: surface {}: The display does not let this window hold the pointer. Click the canvas to ask again.",
                self.name
            );
            return;
        };
        let given = matches!(hold.server, Server::X(_));
        self.pointer.hold.replace(Some(hold));
        if given {
            self.holds_pointer();
        }
    }

    fn holds(&self) -> bool {
        let hold = self.pointer.hold.borrow();
        hold.as_ref().is_some_and(|hold| hold.held.get())
    }

    /// Whether the key gave the pointer back and is still down. The game does not get its repeats.
    pub(super) fn released_by(&self, keycode: u32) -> bool {
        self.pointer.escape.get() == Some(keycode)
    }

    pub(super) fn ends_release(&self, keycode: u32) {
        if self.released_by(keycode) {
            self.pointer.escape.set(None);
        }
    }

    /// The display has given the pointer.
    fn holds_pointer(&self) {
        if let Some(hold) = &*self.pointer.hold.borrow() {
            hold.held.set(true);
            hold.view.set_cursor_from_name(Some("none"));
            self.inbox.push(super::Input::Hold(true));
        }
    }

    /// Gives the pointer back to the person.
    pub(super) fn let_pointer_go(&self) {
        // Dropping it can call back into this canvas.
        let hold = self.pointer.hold.take();
        if let Some(hold) = hold.filter(|hold| hold.held.get()) {
            for button in hold.buttons.take() {
                self.press_held(input::CANCEL, button);
            }
            self.inbox.push(super::Input::Hold(false));
        }
    }

    /// Passes on how far the pointer went, in points.
    fn turns(&self, [x, y]: [f64; 2]) {
        if [x, y] != [0.; 2] {
            self.inbox.push(super::Input::Point(super::thread::Point {
                kind: super::thread::WAY,
                delta: [x as f32, y as f32],
                ..Default::default()
            }));
        }
    }

    fn hears_held(&self, event: &gdk::Event) -> glib::Propagation {
        use gdk::EventType::{ButtonPress, ButtonRelease, GrabBroken, KeyPress, MotionNotify};
        use glib::Propagation::{Proceed, Stop};
        let kind = event.event_type();
        if self.pointer.hold.borrow().is_none() {
            return Proceed;
        }
        let given = self.holds();
        let key = event.downcast_ref::<gdk::KeyEvent>();
        let escapes = kind == KeyPress && key.is_some_and(|key| key.keyval() == gdk::Key::Escape);
        // A compositor that has yet to answer does not keep the person from the window.
        if escapes || kind == GrabBroken || kind == ButtonPress && !given {
            if escapes && given {
                self.pointer.escape.set(key.map(|key| key.keycode()));
            }
            self.let_pointer_go();
            return if escapes && given { Stop } else { Proceed };
        }
        if !given {
            return Proceed;
        }
        let button = event.downcast_ref::<gdk::ButtonEvent>().map(|e| e.button());
        match (kind, button) {
            (MotionNotify, _) => {
                let hold = self.pointer.hold.borrow();
                if let Some(Server::X(grab)) = hold.as_ref().map(|hold| &hold.server) {
                    self.turns(grab.turned());
                }
            }
            (ButtonPress, Some(button)) => {
                if let Some(hold) = &*self.pointer.hold.borrow() {
                    hold.buttons.borrow_mut().push(button);
                }
                self.press_held(input::DOWN, button);
            }
            (ButtonRelease, Some(button)) => {
                let down = self.pointer.hold.borrow().as_ref().is_some_and(|hold| {
                    let mut buttons = hold.buttons.borrow_mut();
                    let place = buttons.iter().position(|down| *down == button);
                    place.map(|place| buttons.remove(place)).is_some()
                });
                if down {
                    self.press_held(input::UP, button);
                }
            }
            _ => return Proceed,
        }
        Stop
    }
}
