//! How the display under a window is turned. GDK does not report it, so this asks the display
//! server on a connection of its own. Only an app that reads the orientation opens one.
use super::worker::Action;
use exact_plan::orientation;
use gtk4::{gdk, glib, prelude::*, Window};
use std::{
    cell::{Cell, RefCell},
    os::fd::{AsRawFd, RawFd},
    rc::Rc,
    sync::mpsc::{self, Sender},
    time::Duration,
};

mod wayland;
mod x11;

/// A display that is on.
#[derive(Clone, Debug, PartialEq)]
struct Output {
    /// Its connector, such as `DP-1`, which GDK knows too.
    name: String,
    /// Its [`orientation::SCREEN`] bits.
    screen: u32,
}

impl Output {
    /// Both servers count the turn of the picture counterclockwise. `width` and `height` are those
    /// of the turned picture.
    fn new(name: String, counterclockwise: u32, (width, height): (i32, i32)) -> Self {
        let screen = orientation::display(4 - counterclockwise % 4, width > height);
        Self { name, screen }
    }
}

enum Server {
    X(x11::Server),
    Wayland(wayland::Server),
}

impl Server {
    fn open(display: &gdk::Display) -> Option<Self> {
        let backend = display.backend();
        if backend.is_x11() {
            x11::Server::open(&display.name()).map(Self::X)
        } else if backend.is_wayland() {
            wayland::Server::open().map(Self::Wayland)
        } else {
            None
        }
    }

    fn fd(&self) -> RawFd {
        match self {
            Self::X(server) => server.fd().as_raw_fd(),
            Self::Wayland(server) => server.fd().as_raw_fd(),
        }
    }

    /// The displays after every event that has arrived; `None` once the server is gone.
    fn outputs(&mut self) -> Option<Vec<Output>> {
        match self {
            Self::X(server) => server.outputs(),
            Self::Wayland(server) => server.outputs(),
        }
    }
}

/// The display with this connector. A compositor older than `wl_output` 4 names none, and then
/// only a single display is certain. `shown` is whether the window is on a display yet.
fn find<'a>(outputs: &'a [Output], shown: bool, name: Option<&str>) -> Option<&'a Output> {
    match outputs {
        [only] => Some(only),
        _ if shown => outputs.iter().find(|o| Some(o.name.as_str()) == name),
        _ => outputs.first(),
    }
}

/// The bits of the display that shows the window. A window that is not on one yet gets the first.
fn screen(window: &Window, outputs: &[Output]) -> u32 {
    let display = WidgetExt::display(window);
    let shown = window
        .surface()
        .and_then(|surface| display.monitor_at_surface(&surface));
    let name = shown.as_ref().and_then(|monitor| monitor.connector());
    if let Some(output) = find(outputs, shown.is_some(), name.as_deref()) {
        return output.screen;
    }
    // Without an answer of the server, the shape gives the primary position, as in a browser that
    // lacks `screen.orientation`.
    let first = || display.monitors().item(0).and_downcast::<gdk::Monitor>();
    let size = shown.or_else(first).map(|monitor| monitor.geometry());
    size.map_or(0, |s| orientation::display(0, s.width() > s.height()))
}

/// Read the window's display, and send each later turn as [`Action::Turned`].
fn follow(window: &Window, input: Sender<Action>) -> u32 {
    let mut server = Server::open(&WidgetExt::display(window));
    let outputs = server.as_mut().and_then(Server::outputs);
    let outputs = Rc::new(RefCell::new(outputs.unwrap_or_default()));
    let first = screen(window, &outputs.borrow());
    let tell = {
        let (weak, outputs, last) = (window.downgrade(), outputs.clone(), Cell::new(first));
        Rc::new(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let now = screen(&window, &outputs.borrow());
            if last.replace(now) != now {
                let _ = input.send(Action::Turned(now));
            }
        })
    };
    if let Some(surface) = window.surface() {
        let (enter, leave) = (tell.clone(), tell.clone());
        surface.connect_enter_monitor(move |_, _| enter());
        surface.connect_leave_monitor(move |_, _| leave());
    }
    if let Some(mut server) = server {
        let source = Rc::new(Cell::new(None));
        let ended = source.clone();
        let events = glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR;
        let id = glib::unix_fd_add_local(server.fd(), events, move |_, _| {
            let Some(now) = server.outputs() else {
                ended.set(None);
                return glib::ControlFlow::Break;
            };
            outputs.replace(now);
            tell();
            glib::ControlFlow::Continue
        });
        source.set(Some(id));
        window.connect_destroy(move |_| {
            if let Some(id) = source.take() {
                id.remove();
            }
        });
    }
    first
}

/// Lets the worker, which has the plan, ask the thread that has the window.
pub(super) struct Door {
    window: glib::SendWeakRef<Window>,
    input: Sender<Action>,
}

impl Door {
    pub fn new(window: &Window, input: &Sender<Action>) -> Self {
        Self {
            window: window.downgrade().into(),
            input: input.clone(),
        }
    }

    /// How the display is turned now. The worker hears of each later turn.
    pub fn follow(&self) -> u32 {
        let (window, input) = (self.window.clone(), self.input.clone());
        let (answer, first) = mpsc::channel();
        glib::MainContext::default().spawn(async move {
            let Some(window) = window.upgrade() else {
                return;
            };
            let now = follow(&window, input.clone());
            if answer.send(now).is_err() {
                let _ = input.send(Action::Turned(now));
            }
        });
        // A window that closes meanwhile never answers.
        first
            .recv_timeout(Duration::from_secs(1))
            .unwrap_or_default()
    }
}

#[cfg(all(test, feature = "context-menus", feature = "origin"))]
#[path = "turn_tests.rs"]
mod tests;
