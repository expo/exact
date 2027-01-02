//! A grab on X11. The server gives a program only the place of the pointer, which stops at the edge of
//! the screen, so the pointer goes back to the middle of the canvas before it comes there. Near an edge
//! of the monitor it goes back to a place further in.
use super::*;
use std::ffi::{c_uint, c_ulong};

type Display = *mut c_void;
type Window = c_ulong;

/// `XIEventMask` of `XInput2.h`.
#[repr(C)]
struct EventMask {
    device: c_int,
    len: c_int,
    mask: *mut u8,
}

functions!(Api {
    gdk_x11_display_get_xdisplay(*mut c_void) -> Display;
    gdk_x11_surface_get_xid(*mut c_void) -> Window;
    gdk_x11_device_get_id(*mut c_void) -> c_int;
    XIGrabDevice(Display, c_int, Window, c_ulong, c_ulong, c_int, c_int, c_int, *mut EventMask) -> c_int;
    XIUngrabDevice(Display, c_int, c_ulong) -> c_int;
    XQueryPointer(Display, Window, *mut Window, *mut Window, *mut c_int, *mut c_int, *mut c_int, *mut c_int, *mut c_uint) -> c_int;
    XWarpPointer(Display, Window, Window, c_int, c_int, c_uint, c_uint, c_int, c_int) -> c_int;
    XFlush(Display) -> c_int;
});

/// How far from the middle the pointer goes before it is sent back, in pixels. A step back costs
/// the server the part of a pixel that the pointer had gone.
const FAR: i32 = 64;
/// How far from each edge of the monitor the pointer is then, so that it can go [`FAR`] each way and
/// one fast move further.
const CLEAR: i32 = 4 * FAR;
/// `XIGrabModeAsync`, `XIGrabSuccess` and `CurrentTime`.
const ASYNC: c_int = 1;
const SUCCESS: c_int = 0;
const NOW: c_ulong = 0;

pub(super) struct Grab {
    api: Api,
    /// Keeps the connection open.
    _gdk: gdk::Display,
    display: Display,
    window: Window,
    device: c_int,
    /// The pixels of a point.
    scale: f64,
    /// Where the person clicked, where the pointer goes back to, and where it was last, on the
    /// screen.
    home: [i32; 2],
    middle: [i32; 2],
    last: Cell<[i32; 2]>,
}

impl Grab {
    /// `to_middle` is the way in points from the pointer to the middle of the canvas.
    pub fn new(
        gdk: &gdk::Display,
        surface: &gdk::Surface,
        pointer: &gdk::Device,
        to_middle: [f32; 2],
    ) -> Option<Self> {
        let api = Api::find()?;
        // SAFETY: The caller found an X11 display, so these are of its kinds.
        let (display, window, device) = unsafe {
            (
                (api.gdk_x11_display_get_xdisplay)(gdk.as_ptr().cast()),
                (api.gdk_x11_surface_get_xid)(surface.as_ptr().cast()),
                (api.gdk_x11_device_get_id)(pointer.as_ptr().cast()),
            )
        };
        // ButtonPress, ButtonRelease, Motion and Enter are the events 4 to 7, and Leave is 8.
        let mut events = [0b1111_0000u8, 1];
        let mut mask = EventMask {
            device,
            len: events.len() as c_int,
            mask: events.as_mut_ptr(),
        };
        let none = 0;
        // Every event goes to the window, also those outside it.
        // SAFETY: The mask lives until the call returns. The window and the device are GTK's own.
        let got = unsafe {
            (api.XIGrabDevice)(
                display, device, window, NOW, none, ASYNC, ASYNC, 0, &mut mask,
            )
        };
        if got != SUCCESS {
            // Another program has the pointer.
            return None;
        }
        let mut grab = Self {
            api,
            _gdk: gdk.clone(),
            display,
            window,
            device,
            scale: surface.scale(),
            home: [0; 2],
            middle: [0; 2],
            last: Cell::default(),
        };
        grab.home = grab.place();
        let mut way = to_middle.map(|way| (f64::from(way) * grab.scale) as i32);
        if let Some(monitor) = gdk.monitor_at_surface(surface) {
            let area = monitor.geometry();
            let sides = [(area.x(), area.width()), (area.y(), area.height())];
            for (i, side) in sides.into_iter().enumerate() {
                let [start, length] = [side.0, side.1].map(|s| (f64::from(s) * grab.scale) as i32);
                let clear = CLEAR.min(length / 2);
                let middle = grab.home[i] + way[i];
                way[i] = middle.clamp(start + clear, start + length - clear) - grab.home[i];
            }
        }
        grab.warp(way);
        grab.middle = grab.place();
        grab.last.set(grab.middle);
        Some(grab)
    }

    fn place(&self) -> [i32; 2] {
        let (mut x, mut y, mut mask) = (0, 0, 0);
        let (mut root, mut child, mut left, mut top) = (0, 0, 0, 0);
        // SAFETY: The places for the answer live until the call returns.
        unsafe {
            (self.api.XQueryPointer)(
                self.display,
                self.window,
                &mut root,
                &mut child,
                &mut x,
                &mut y,
                &mut left,
                &mut top,
                &mut mask,
            )
        };
        [x, y]
    }

    /// Moves the pointer by this way from where it is by then, so what the person moves
    /// meanwhile is not lost.
    fn warp(&self, [x, y]: [i32; 2]) {
        // SAFETY: Without windows the way counts from the pointer.
        unsafe { (self.api.XWarpPointer)(self.display, 0, 0, 0, 0, 0, 0, x, y) };
    }

    /// How far the pointer went since the last call, in points.
    pub fn turned(&self) -> [f64; 2] {
        let (now, last) = (self.place(), self.last.get());
        let back = [self.middle[0] - now[0], self.middle[1] - now[1]];
        if back.iter().any(|way| way.abs() > FAR) {
            self.warp(back);
            self.last.set(self.middle);
        } else {
            self.last.set(now);
        }
        [now[0] - last[0], now[1] - last[1]].map(|way| f64::from(way) / self.scale)
    }
}
impl Drop for Grab {
    fn drop(&mut self) {
        let now = self.place();
        self.warp([self.home[0] - now[0], self.home[1] - now[1]]);
        // SAFETY: The display is open, since `_gdk` holds it.
        unsafe {
            (self.api.XIUngrabDevice)(self.display, self.device, NOW);
            (self.api.XFlush)(self.display);
        }
    }
}
