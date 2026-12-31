//! Dynamic `dlopen`/`dlsym` GLib + GIO D-Bus bindings shared by Linux Step 5d services
//! (`logind`, Secret Service presence check, xdg-desktop-portal) with zero compile-time GTK
//! requirement and zero process-wide mutable state (`OnceLock` function table only, P9/P12).

use std::{
    ffi::{c_char, c_int, c_void, CStr, CString},
    ptr,
    sync::OnceLock,
};

pub(super) const RTLD_NOW: c_int = 2;
pub(super) const G_BUS_TYPE_SYSTEM: c_int = 1;
pub(super) const G_BUS_TYPE_SESSION: c_int = 2;
pub(super) const G_DBUS_CALL_FLAGS_NONE: u32 = 0;
pub(super) const G_DBUS_CALL_FLAGS_NO_AUTO_START: u32 = 1;
pub(super) const G_DBUS_SIGNAL_FLAGS_NONE: u32 = 0;
pub(super) const G_DBUS_CONNECTION_FLAGS_AUTHENTICATION_CLIENT: u32 = 1 << 0;
pub(super) const G_DBUS_CONNECTION_FLAGS_MESSAGE_BUS_CONNECTION: u32 = 1 << 3;

#[repr(C)]
pub(super) struct GError {
    pub domain: u32,
    pub code: c_int,
    pub message: *const c_char,
}

pub(super) type GSourceFunc = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(super) type GDestroyNotify = unsafe extern "C" fn(*mut c_void);
pub(super) type GDBusSignalCallback = unsafe extern "C" fn(
    connection: *mut c_void,
    sender_name: *const c_char,
    object_path: *const c_char,
    interface_name: *const c_char,
    signal_name: *const c_char,
    parameters: *mut c_void,
    user_data: *mut c_void,
);

unsafe extern "C" {
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

#[derive(Clone, Copy)]
pub(super) struct GioDbusApi {
    // GLib
    pub g_main_context_new: unsafe extern "C" fn() -> *mut c_void,
    pub g_main_context_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_main_context_unref: unsafe extern "C" fn(*mut c_void),
    pub g_main_context_push_thread_default: unsafe extern "C" fn(*mut c_void),
    pub g_main_context_pop_thread_default: unsafe extern "C" fn(*mut c_void),
    pub g_main_context_invoke_full: unsafe extern "C" fn(
        *mut c_void,
        c_int,
        Option<GSourceFunc>,
        *mut c_void,
        Option<GDestroyNotify>,
    ),
    pub g_main_loop_new: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
    pub g_main_loop_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_main_loop_run: unsafe extern "C" fn(*mut c_void),
    pub g_main_loop_quit: unsafe extern "C" fn(*mut c_void),
    pub g_main_loop_unref: unsafe extern "C" fn(*mut c_void),
    pub g_error_free: unsafe extern "C" fn(*mut GError),
    // GVariant
    pub g_variant_type_new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub g_variant_type_free: unsafe extern "C" fn(*mut c_void),
    pub g_variant_builder_new: unsafe extern "C" fn(*const c_void) -> *mut c_void,
    pub g_variant_builder_add_value: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub g_variant_builder_end: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_variant_builder_unref: unsafe extern "C" fn(*mut c_void),
    pub g_variant_new_string: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub g_variant_new_boolean: unsafe extern "C" fn(c_int) -> *mut c_void,
    pub g_variant_new_uint32: unsafe extern "C" fn(u32) -> *mut c_void,
    pub g_variant_new_handle: unsafe extern "C" fn(i32) -> *mut c_void,
    pub g_variant_new_variant: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_variant_new_dict_entry: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    pub g_variant_new_tuple: unsafe extern "C" fn(*const *mut c_void, usize) -> *mut c_void,
    pub g_variant_new_array:
        unsafe extern "C" fn(*const c_void, *const *mut c_void, usize) -> *mut c_void,
    pub g_variant_unref: unsafe extern "C" fn(*mut c_void),
    pub g_variant_n_children: unsafe extern "C" fn(*mut c_void) -> usize,
    pub g_variant_get_child_value: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    pub g_variant_get_boolean: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub g_variant_get_uint32: unsafe extern "C" fn(*mut c_void) -> u32,
    pub g_variant_get_handle: unsafe extern "C" fn(*mut c_void) -> i32,
    pub g_variant_get_string: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    pub g_variant_lookup_value:
        unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void) -> *mut c_void,
    // GObject
    pub g_object_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_object_unref: unsafe extern "C" fn(*mut c_void),
    // GIO Cancellable + D-Bus
    pub g_cancellable_new: unsafe extern "C" fn() -> *mut c_void,
    pub g_cancellable_cancel: unsafe extern "C" fn(*mut c_void),
    pub g_bus_get_sync: unsafe extern "C" fn(c_int, *mut c_void, *mut *mut GError) -> *mut c_void,
    pub g_dbus_connection_new_for_address_sync: unsafe extern "C" fn(
        *const c_char,
        u32,
        *mut c_void,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
    pub g_dbus_connection_get_unique_name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    pub g_dbus_connection_call_sync: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
        *const c_void,
        u32,
        c_int,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
    pub g_dbus_connection_call_with_unix_fd_list_sync: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
        *const c_void,
        u32,
        c_int,
        *mut c_void,
        *mut *mut c_void,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
    pub g_unix_fd_list_new_from_array: unsafe extern "C" fn(*const c_int, c_int) -> *mut c_void,
    pub g_unix_fd_list_get: unsafe extern "C" fn(*mut c_void, c_int, *mut *mut GError) -> c_int,
    pub g_dbus_connection_signal_subscribe: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        u32,
        Option<GDBusSignalCallback>,
        *mut c_void,
        Option<GDestroyNotify>,
    ) -> u32,
    pub g_dbus_connection_signal_unsubscribe: unsafe extern "C" fn(*mut c_void, u32),
    pub g_dbus_connection_close_sync:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int,
}

unsafe impl Send for GioDbusApi {}
unsafe impl Sync for GioDbusApi {}

fn last_dlerror() -> String {
    unsafe { dlerror().as_ref().map(|p| CStr::from_ptr(p)) }.map_or_else(
        || "unknown dynamic linker error".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

pub(super) fn open_so(name: &CStr) -> Result<*mut c_void, String> {
    let handle = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return Err(format!(
            "cannot load {} ({})",
            name.to_string_lossy(),
            last_dlerror()
        ));
    }
    Ok(handle)
}

pub(super) unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    let ptr = unsafe { dlsym(handle, name.as_ptr()) };
    if ptr.is_null() {
        return Err(format!(
            "missing symbol {}: {}",
            name.to_string_lossy(),
            last_dlerror()
        ));
    }
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

static CACHED_GIO: OnceLock<Result<GioDbusApi, String>> = OnceLock::new();

impl GioDbusApi {
    pub(super) fn load() -> Result<Self, String> {
        CACHED_GIO.get_or_init(Self::load_uncached).clone()
    }

    fn load_uncached() -> Result<Self, String> {
        let glib = open_so(c"libglib-2.0.so.0")?;
        let gobj = open_so(c"libgobject-2.0.so.0")?;
        let gio = open_so(c"libgio-2.0.so.0")?;
        unsafe {
            Ok(Self {
                g_main_context_new: load_sym(glib, c"g_main_context_new")?,
                g_main_context_ref: load_sym(glib, c"g_main_context_ref")?,
                g_main_context_unref: load_sym(glib, c"g_main_context_unref")?,
                g_main_context_push_thread_default: load_sym(
                    glib,
                    c"g_main_context_push_thread_default",
                )?,
                g_main_context_pop_thread_default: load_sym(
                    glib,
                    c"g_main_context_pop_thread_default",
                )?,
                g_main_context_invoke_full: load_sym(glib, c"g_main_context_invoke_full")?,
                g_main_loop_new: load_sym(glib, c"g_main_loop_new")?,
                g_main_loop_ref: load_sym(glib, c"g_main_loop_ref")?,
                g_main_loop_run: load_sym(glib, c"g_main_loop_run")?,
                g_main_loop_quit: load_sym(glib, c"g_main_loop_quit")?,
                g_main_loop_unref: load_sym(glib, c"g_main_loop_unref")?,
                g_error_free: load_sym(glib, c"g_error_free")?,
                g_variant_type_new: load_sym(glib, c"g_variant_type_new")?,
                g_variant_type_free: load_sym(glib, c"g_variant_type_free")?,
                g_variant_builder_new: load_sym(glib, c"g_variant_builder_new")?,
                g_variant_builder_add_value: load_sym(glib, c"g_variant_builder_add_value")?,
                g_variant_builder_end: load_sym(glib, c"g_variant_builder_end")?,
                g_variant_builder_unref: load_sym(glib, c"g_variant_builder_unref")?,
                g_variant_new_string: load_sym(glib, c"g_variant_new_string")?,
                g_variant_new_boolean: load_sym(glib, c"g_variant_new_boolean")?,
                g_variant_new_uint32: load_sym(glib, c"g_variant_new_uint32")?,
                g_variant_new_handle: load_sym(glib, c"g_variant_new_handle")?,
                g_variant_new_variant: load_sym(glib, c"g_variant_new_variant")?,
                g_variant_new_dict_entry: load_sym(glib, c"g_variant_new_dict_entry")?,
                g_variant_new_tuple: load_sym(glib, c"g_variant_new_tuple")?,
                g_variant_new_array: load_sym(glib, c"g_variant_new_array")?,
                g_variant_unref: load_sym(glib, c"g_variant_unref")?,
                g_variant_n_children: load_sym(glib, c"g_variant_n_children")?,
                g_variant_get_child_value: load_sym(glib, c"g_variant_get_child_value")?,
                g_variant_get_boolean: load_sym(glib, c"g_variant_get_boolean")?,
                g_variant_get_uint32: load_sym(glib, c"g_variant_get_uint32")?,
                g_variant_get_handle: load_sym(glib, c"g_variant_get_handle")?,
                g_variant_get_string: load_sym(glib, c"g_variant_get_string")?,
                g_variant_lookup_value: load_sym(glib, c"g_variant_lookup_value")?,
                g_object_ref: load_sym(gobj, c"g_object_ref")?,
                g_object_unref: load_sym(gobj, c"g_object_unref")?,
                g_cancellable_new: load_sym(gio, c"g_cancellable_new")?,
                g_cancellable_cancel: load_sym(gio, c"g_cancellable_cancel")?,
                g_bus_get_sync: load_sym(gio, c"g_bus_get_sync")?,
                g_dbus_connection_new_for_address_sync: load_sym(
                    gio,
                    c"g_dbus_connection_new_for_address_sync",
                )?,
                g_dbus_connection_get_unique_name: load_sym(
                    gio,
                    c"g_dbus_connection_get_unique_name",
                )?,
                g_dbus_connection_call_sync: load_sym(gio, c"g_dbus_connection_call_sync")?,
                g_dbus_connection_call_with_unix_fd_list_sync: load_sym(
                    gio,
                    c"g_dbus_connection_call_with_unix_fd_list_sync",
                )?,
                g_unix_fd_list_new_from_array: load_sym(gio, c"g_unix_fd_list_new_from_array")?,
                g_unix_fd_list_get: load_sym(gio, c"g_unix_fd_list_get")?,
                g_dbus_connection_signal_subscribe: load_sym(
                    gio,
                    c"g_dbus_connection_signal_subscribe",
                )?,
                g_dbus_connection_signal_unsubscribe: load_sym(
                    gio,
                    c"g_dbus_connection_signal_unsubscribe",
                )?,
                g_dbus_connection_close_sync: load_sym(gio, c"g_dbus_connection_close_sync")?,
            })
        }
    }
}

pub(super) fn take_gerror(api: GioDbusApi, err: *mut GError) -> String {
    if err.is_null() {
        return "GLib error".to_owned();
    }
    let msg = unsafe {
        (*err)
            .message
            .as_ref()
            .map(|p| CStr::from_ptr(p).to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("GLib error code {}", (*err).code))
    };
    unsafe { (api.g_error_free)(err) };
    msg
}

/// Opens a fresh private D-Bus connection to `address`, or returns the shared bus for `bus_type`.
pub(super) fn connect_bus(
    api: GioDbusApi,
    bus_type: c_int,
    address_override: Option<&str>,
) -> Result<(*mut c_void, bool), String> {
    connect_bus_cancellable(api, bus_type, address_override, ptr::null_mut())
}

/// Opens a D-Bus connection like [`connect_bus`], cancelling promptly when `cancellable` fires.
pub(super) fn connect_bus_cancellable(
    api: GioDbusApi,
    bus_type: c_int,
    address_override: Option<&str>,
    cancellable: *mut c_void,
) -> Result<(*mut c_void, bool), String> {
    let mut err: *mut GError = ptr::null_mut();
    if let Some(addr) = address_override.filter(|s| !s.is_empty()) {
        let c_addr = CString::new(addr).map_err(|e| e.to_string())?;
        let conn = unsafe {
            (api.g_dbus_connection_new_for_address_sync)(
                c_addr.as_ptr(),
                G_DBUS_CONNECTION_FLAGS_AUTHENTICATION_CLIENT
                    | G_DBUS_CONNECTION_FLAGS_MESSAGE_BUS_CONNECTION,
                ptr::null_mut(),
                cancellable,
                &mut err,
            )
        };
        if conn.is_null() {
            return Err(take_gerror(api, err));
        }
        return Ok((conn, true));
    }
    let conn = unsafe { (api.g_bus_get_sync)(bus_type, cancellable, &mut err) };
    if conn.is_null() {
        return Err(take_gerror(api, err));
    }
    Ok((conn, false))
}

/// Checks whether `target_name` is active or activatable on `conn` without auto-starting it.
pub(super) fn dbus_name_available(
    api: GioDbusApi,
    conn: *mut c_void,
    target_name: &str,
) -> Result<bool, String> {
    for method in [c"ListNames", c"ListActivatableNames"] {
        let mut err: *mut GError = ptr::null_mut();
        let reply = unsafe {
            (api.g_dbus_connection_call_sync)(
                conn,
                c"org.freedesktop.DBus".as_ptr(),
                c"/org/freedesktop/DBus".as_ptr(),
                c"org.freedesktop.DBus".as_ptr(),
                method.as_ptr(),
                ptr::null_mut(),
                ptr::null(),
                G_DBUS_CALL_FLAGS_NO_AUTO_START,
                2_000,
                ptr::null_mut(),
                &mut err,
            )
        };
        if reply.is_null() {
            return Err(take_gerror(api, err));
        }
        let arr = unsafe { (api.g_variant_get_child_value)(reply, 0) };
        let count = unsafe { (api.g_variant_n_children)(arr) };
        let mut found = false;
        for i in 0..count {
            let item = unsafe { (api.g_variant_get_child_value)(arr, i) };
            let mut len = 0usize;
            let s_ptr = unsafe { (api.g_variant_get_string)(item, &mut len) };
            if !s_ptr.is_null() {
                let bytes = unsafe { std::slice::from_raw_parts(s_ptr.cast::<u8>(), len) };
                if bytes == target_name.as_bytes() {
                    found = true;
                }
            }
            unsafe { (api.g_variant_unref)(item) };
            if found {
                break;
            }
        }
        unsafe {
            (api.g_variant_unref)(arr);
            (api.g_variant_unref)(reply);
        }
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}
