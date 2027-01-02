//! A lock on Wayland, by the protocols `pointer-constraints-unstable-v1` and
//! `relative-pointer-unstable-v1`. GTK reads the connection, and calls back what the lock hears.
use super::*;

type Proxy = *mut c_void;

/// `wl_argument`, as far as these requests use it.
#[repr(C)]
union Argument {
    number: u32,
    pointer: *const c_void,
}
fn number(number: u32) -> Argument {
    // The server reads no more than the number.
    let mut argument = Argument {
        pointer: std::ptr::null(),
    };
    argument.number = number;
    argument
}
fn pointer(pointer: *const c_void) -> Argument {
    Argument { pointer }
}
/// The place of an object that the request makes, or an object that it leaves out.
const NONE: Argument = Argument {
    pointer: std::ptr::null(),
};

/// `wl_message`, with a letter for each argument.
#[repr(C)]
struct Message {
    name: *const c_char,
    signature: *const c_char,
    types: *const [*const Interface; 6],
}
/// `wl_interface`.
#[repr(C)]
struct Interface {
    name: *const c_char,
    version: c_int,
    request_count: c_int,
    requests: *const Message,
    event_count: c_int,
    events: *const Message,
}
// SAFETY: They point to constants alone.
unsafe impl Sync for Message {}
// SAFETY: As above.
unsafe impl Sync for Interface {}

const fn message(name: &'static CStr, signature: &'static CStr) -> Message {
    Message {
        name: name.as_ptr(),
        signature: signature.as_ptr(),
        // libwayland takes the type of a new object from the call, and no event here has one.
        types: &[std::ptr::null(); 6],
    }
}
const fn interface(
    name: &'static CStr,
    requests: &'static [Message],
    events: &'static [Message],
) -> Interface {
    Interface {
        name: name.as_ptr(),
        version: 1,
        request_count: requests.len() as c_int,
        requests: requests.as_ptr(),
        event_count: events.len() as c_int,
        events: events.as_ptr(),
    }
}

// Each request and event has the number of its place here. The first request ends the object.
static CONSTRAINTS: Interface = interface(
    c"zwp_pointer_constraints_v1",
    &[
        message(c"destroy", c""),
        message(c"lock_pointer", c"noo?ou"),
        message(c"confine_pointer", c"noo?ou"),
    ],
    &[],
);
static LOCKED: Interface = interface(
    c"zwp_locked_pointer_v1",
    &[
        message(c"destroy", c""),
        message(c"set_cursor_position_hint", c"ff"),
        message(c"set_region", c"?o"),
    ],
    &[message(c"locked", c""), message(c"unlocked", c"")],
);
static MOTIONS: Interface = interface(
    c"zwp_relative_pointer_manager_v1",
    &[
        message(c"destroy", c""),
        message(c"get_relative_pointer", c"no"),
    ],
    &[],
);
static MOTION: Interface = interface(
    c"zwp_relative_pointer_v1",
    &[message(c"destroy", c"")],
    &[message(c"relative_motion", c"uuffff")],
);
const DESTROY: u32 = 0;
/// `lock_pointer` and `get_relative_pointer`.
const MAKE: u32 = 1;
/// The lock ends when the compositor takes the pointer back.
const ONESHOT: u32 = 1;
/// `WL_MARSHAL_FLAG_DESTROY`.
const AND_DESTROY: u32 = 1;
/// `wl_display.get_registry` and `wl_registry.bind`.
const GET_REGISTRY: u32 = 1;
const BIND: u32 = 0;

functions!(Api {
    gdk_wayland_display_get_wl_display(*mut c_void) -> Proxy;
    gdk_wayland_surface_get_wl_surface(*mut c_void) -> Proxy;
    gdk_wayland_device_get_wl_pointer(*mut c_void) -> Proxy;
    wl_display_create_queue(Proxy) -> *mut c_void;
    wl_display_roundtrip_queue(Proxy, *mut c_void) -> c_int;
    wl_event_queue_destroy(*mut c_void) -> ();
    wl_proxy_create_wrapper(Proxy) -> Proxy;
    wl_proxy_wrapper_destroy(Proxy) -> ();
    wl_proxy_set_queue(Proxy, *mut c_void) -> ();
    wl_proxy_add_listener(Proxy, *const c_void, *mut c_void) -> c_int;
    wl_proxy_destroy(Proxy) -> ();
    wl_proxy_marshal_array_flags(Proxy, u32, *const Interface, u32, u32, *mut Argument) -> Proxy;
});

/// The numbers of the two managers among what the compositor offers.
#[derive(Default)]
struct Offered {
    constraints: Option<u32>,
    motions: Option<u32>,
}
#[repr(C)]
struct HearsRegistry {
    global: extern "C" fn(*mut c_void, Proxy, u32, *const c_char, u32),
    global_remove: extern "C" fn(*mut c_void, Proxy, u32),
}
static REGISTRY: HearsRegistry = HearsRegistry {
    global: offered,
    global_remove: gone,
};
extern "C" fn offered(data: *mut c_void, _: Proxy, number: u32, name: *const c_char, _: u32) {
    // SAFETY: `find` lends both during the round trip.
    let (to, name) = unsafe { (&mut *data.cast::<Offered>(), CStr::from_ptr(name)) };
    let is = |interface: &Interface| {
        // SAFETY: The names are constants.
        name == unsafe { CStr::from_ptr(interface.name) }
    };
    if is(&CONSTRAINTS) {
        to.constraints = Some(number);
    } else if is(&MOTIONS) {
        to.motions = Some(number);
    }
}
extern "C" fn gone(_: *mut c_void, _: Proxy, _: u32) {}

#[repr(C)]
struct HearsLock {
    locked: extern "C" fn(*mut c_void, Proxy),
    unlocked: extern "C" fn(*mut c_void, Proxy),
}
static LOCK: HearsLock = HearsLock { locked, unlocked };

#[repr(C)]
struct HearsMotion {
    relative_motion: extern "C" fn(*mut c_void, Proxy, u32, u32, i32, i32, i32, i32),
}
static WAY: HearsMotion = HearsMotion { relative_motion };

/// # Safety
/// `data` is what a [`Lock`] that is open gave its listeners.
unsafe fn live(data: *mut c_void) -> Option<Rc<Live>> {
    // SAFETY: Passed on from the caller. The lock can end once this borrow is over.
    unsafe { &*data.cast::<Weak<Live>>() }.upgrade()
}
extern "C" fn locked(data: *mut c_void, _: Proxy) {
    // SAFETY: libwayland calls no listener of an object that has ended.
    if let Some(live) = unsafe { live(data) } {
        live.holds_pointer();
    }
}
extern "C" fn unlocked(data: *mut c_void, _: Proxy) {
    // SAFETY: As above.
    if let Some(live) = unsafe { live(data) } {
        live.let_pointer_go();
    }
}
/// The first way has the acceleration that the person chose, as on a page. The second has none.
extern "C" fn relative_motion(
    data: *mut c_void,
    _: Proxy,
    _: u32,
    _: u32,
    x: i32,
    y: i32,
    _: i32,
    _: i32,
) {
    // SAFETY: As above.
    if let Some(live) = unsafe { live(data) } {
        if live.holds() {
            // The numbers have 8 bits after the point.
            live.turns([x, y].map(|way| f64::from(way) / 256.));
        }
    }
}

impl Api {
    /// Sends a request, and answers the object that it makes.
    ///
    /// # Safety
    /// The object is open, and the arguments and `makes` are those of the request.
    unsafe fn ask(
        &self,
        to: Proxy,
        request: u32,
        makes: *const Interface,
        arguments: &mut [Argument],
    ) -> Proxy {
        // SAFETY: Passed on from the caller.
        unsafe {
            (self.wl_proxy_marshal_array_flags)(to, request, makes, 1, 0, arguments.as_mut_ptr())
        }
    }
}

/// The managers of the constraints and of the motions, if the compositor has both.
type Managers = Option<[Proxy; 2]>;
/// Where the display keeps them until it closes. A compositor keeps each registry that it was asked
/// for as long, so this asks for one.
const MANAGERS: &str = "exact-pointer-managers";

/// # Safety
/// `display` is the connection of `gdk`, which this thread reads.
unsafe fn managers(api: &Api, gdk: &gdk::Display, display: Proxy) -> Managers {
    // SAFETY: Only this function uses the name, and always with this type.
    if let Some(known) = unsafe { gdk.data::<Managers>(MANAGERS) } {
        // SAFETY: The display keeps the value.
        return unsafe { *known.as_ref() };
    }
    // SAFETY: Passed on from the caller.
    let found = unsafe { find(api, display) };
    // SAFETY: As above.
    unsafe { gdk.set_data::<Managers>(MANAGERS, found) };
    found
}

/// # Safety
/// As for [`managers`].
unsafe fn find(api: &Api, display: Proxy) -> Managers {
    let registry_interface = symbol(c"wl_registry_interface")?.cast::<Interface>();
    let mut offers = Offered::default();
    // SAFETY: Each request has the arguments of its signature, and the registry and its queue end
    // before `offers` does.
    unsafe {
        // A queue of its own keeps the events of GTK out of this round trip.
        let queue = (api.wl_display_create_queue)(display);
        let asker = (api.wl_proxy_create_wrapper)(display);
        (api.wl_proxy_set_queue)(asker, queue);
        let registry = api.ask(asker, GET_REGISTRY, registry_interface, &mut [NONE]);
        (api.wl_proxy_wrapper_destroy)(asker);
        let hears = (&raw const REGISTRY).cast();
        (api.wl_proxy_add_listener)(registry, hears, (&raw mut offers).cast());
        (api.wl_display_roundtrip_queue)(display, queue);
        let bind = |global, interface: &'static Interface| {
            let name = pointer(interface.name.cast());
            let mut arguments = [number(global), name, number(1), NONE];
            let manager = api.ask(registry, BIND, interface, &mut arguments);
            // What it makes is heard in GTK's own queue.
            (api.wl_proxy_set_queue)(manager, std::ptr::null_mut());
            manager
        };
        let managers = offers.constraints.zip(offers.motions);
        let managers = managers.map(|(c, m)| [bind(c, &CONSTRAINTS), bind(m, &MOTIONS)]);
        (api.wl_proxy_destroy)(registry);
        (api.wl_event_queue_destroy)(queue);
        managers
    }
}

pub(super) struct Lock {
    api: Api,
    /// Keeps the connection open.
    _gdk: gdk::Display,
    lock: Proxy,
    motion: Proxy,
    /// What the listeners get, from `Box::into_raw`.
    live: *mut Weak<Live>,
}

impl Lock {
    /// Asks for the lock. The compositor gives it once the window has the pointer and the keyboard.
    pub fn new(
        gdk: &gdk::Display,
        surface: &gdk::Surface,
        device: &gdk::Device,
        live: Weak<Live>,
    ) -> Option<Self> {
        let api = Api::find()?;
        // SAFETY: The caller found a Wayland display, so these are of its kinds. GTK reads the
        // connection on this thread alone. Each request has the arguments of its signature.
        unsafe {
            let display = (api.gdk_wayland_display_get_wl_display)(gdk.as_ptr().cast());
            let surface = (api.gdk_wayland_surface_get_wl_surface)(surface.as_ptr().cast());
            let device = (api.gdk_wayland_device_get_wl_pointer)(device.as_ptr().cast());
            if display.is_null() || surface.is_null() || device.is_null() {
                return None;
            }
            let [constraints, motions] = managers(&api, gdk, display)?;
            let (surface, device) = (surface.cast_const(), device.cast_const());
            let mut arguments = [
                NONE,
                pointer(surface),
                pointer(device),
                NONE,
                number(ONESHOT),
            ];
            let lock = api.ask(constraints, MAKE, &LOCKED, &mut arguments);
            let motion = api.ask(motions, MAKE, &MOTION, &mut [NONE, pointer(device)]);
            let made = Self {
                api,
                _gdk: gdk.clone(),
                lock,
                motion,
                live: Box::into_raw(Box::new(live)),
            };
            let data = made.live.cast();
            (api.wl_proxy_add_listener)(lock, (&raw const LOCK).cast(), data);
            (api.wl_proxy_add_listener)(motion, (&raw const WAY).cast(), data);
            Some(made)
        }
    }

    /// # Safety
    /// The object is open, its first request ends it, and nothing uses it afterwards.
    unsafe fn end(&self, object: Proxy) {
        let (none, arguments) = (std::ptr::null(), std::ptr::null_mut());
        // SAFETY: Passed on from the caller. The request has no arguments.
        unsafe {
            (self.api.wl_proxy_marshal_array_flags)(
                object,
                DESTROY,
                none,
                1,
                AND_DESTROY,
                arguments,
            )
        };
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: Both are open until here, and no listener is called after their end.
        unsafe {
            self.end(self.motion);
            self.end(self.lock);
            drop(Box::from_raw(self.live));
        }
    }
}
