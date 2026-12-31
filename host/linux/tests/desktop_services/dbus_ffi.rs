//! Minimal `libgio-2.0.so.0` / `libglib-2.0.so.0` server-side FFI bindings for the Linux
//! Step 5d test D-Bus mock daemon.

use std::ffi::{c_char, c_int, c_void, CStr};

pub const RTLD_NOW: c_int = 2;
pub const G_DBUS_CONN_AUTH_CLIENT: u32 = 1 << 0;
pub const G_DBUS_CONN_MESSAGE_BUS: u32 = 1 << 3;
pub const G_DBUS_CALL_NONE: u32 = 0;

#[repr(C)]
pub struct GError {
    pub domain: u32,
    pub code: c_int,
    pub message: *const c_char,
}

pub type GSourceFunc = unsafe extern "C" fn(*mut c_void) -> c_int;
pub type GDestroyNotify = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
pub struct GDBusInterfaceVTable {
    pub method_call: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            *mut c_void,
            *mut c_void,
            *mut c_void,
        ),
    >,
    pub get_property: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            *mut *mut GError,
            *mut c_void,
        ) -> *mut c_void,
    >,
    pub set_property: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            *mut c_void,
            *mut *mut GError,
            *mut c_void,
        ) -> c_int,
    >,
    pub padding: [*mut c_void; 8],
}

unsafe extern "C" {
    pub fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    pub fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    pub fn pipe(fds: *mut c_int) -> c_int;
}

pub unsafe fn sym<T: Copy>(lib: *mut c_void, name: &CStr) -> T {
    let p = unsafe { dlsym(lib, name.as_ptr()) };
    assert!(!p.is_null(), "missing symbol {}", name.to_string_lossy());
    unsafe { std::mem::transmute_copy(&p) }
}

#[derive(Clone, Copy)]
pub struct GioServerApi {
    pub g_main_context_new: unsafe extern "C" fn() -> *mut c_void,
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
    pub g_main_loop_run: unsafe extern "C" fn(*mut c_void),
    pub g_main_loop_quit: unsafe extern "C" fn(*mut c_void),
    pub g_main_loop_unref: unsafe extern "C" fn(*mut c_void),
    pub g_error_free: unsafe extern "C" fn(*mut GError),
    pub g_object_unref: unsafe extern "C" fn(*mut c_void),
    pub g_variant_type_new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub g_variant_type_free: unsafe extern "C" fn(*mut c_void),
    pub g_variant_builder_new: unsafe extern "C" fn(*const c_void) -> *mut c_void,
    pub g_variant_builder_add_value: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub g_variant_builder_end: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_variant_builder_unref: unsafe extern "C" fn(*mut c_void),
    pub g_variant_new_string: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub g_variant_new_object_path: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub g_variant_new_boolean: unsafe extern "C" fn(c_int) -> *mut c_void,
    pub g_variant_new_uint32: unsafe extern "C" fn(u32) -> *mut c_void,
    pub g_variant_new_uint64: unsafe extern "C" fn(u64) -> *mut c_void,
    pub g_variant_new_handle: unsafe extern "C" fn(i32) -> *mut c_void,
    pub g_variant_new_variant: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_variant_new_dict_entry: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    pub g_variant_new_tuple: unsafe extern "C" fn(*const *mut c_void, usize) -> *mut c_void,
    pub g_variant_new_array:
        unsafe extern "C" fn(*const c_void, *const *mut c_void, usize) -> *mut c_void,
    pub g_variant_new_fixed_array:
        unsafe extern "C" fn(*const c_void, *const c_void, usize, usize) -> *mut c_void,
    pub g_variant_unref: unsafe extern "C" fn(*mut c_void),
    pub g_variant_n_children: unsafe extern "C" fn(*mut c_void) -> usize,
    pub g_variant_get_child_value: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    pub g_variant_get_boolean: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub g_variant_get_uint32: unsafe extern "C" fn(*mut c_void) -> u32,
    pub g_variant_get_string: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    pub g_variant_get_fixed_array:
        unsafe extern "C" fn(*mut c_void, *mut usize, usize) -> *const c_void,
    pub g_variant_lookup_value:
        unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void) -> *mut c_void,
    pub g_dbus_connection_new_for_address_sync: unsafe extern "C" fn(
        *const c_char,
        u32,
        *mut c_void,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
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
    pub g_dbus_connection_register_object: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *mut c_void,
        *const GDBusInterfaceVTable,
        *mut c_void,
        Option<GDestroyNotify>,
        *mut *mut GError,
    ) -> u32,
    pub g_dbus_connection_unregister_object: unsafe extern "C" fn(*mut c_void, u32) -> c_int,
    pub g_dbus_connection_emit_signal: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
        *mut *mut GError,
    ) -> c_int,
    pub g_dbus_connection_close_sync:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int,
    pub g_dbus_node_info_new_for_xml:
        unsafe extern "C" fn(*const c_char, *mut *mut GError) -> *mut c_void,
    pub g_dbus_node_info_lookup_interface:
        unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    pub g_dbus_node_info_unref: unsafe extern "C" fn(*mut c_void),
    pub g_dbus_method_invocation_return_value: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub g_dbus_method_invocation_return_value_with_unix_fd_list:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
    pub g_dbus_method_invocation_return_dbus_error:
        unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
    pub g_unix_fd_list_new_from_array: unsafe extern "C" fn(*const c_int, c_int) -> *mut c_void,
}

unsafe impl Send for GioServerApi {}
unsafe impl Sync for GioServerApi {}

impl GioServerApi {
    pub fn load() -> Self {
        unsafe {
            let glib = dlopen(c"libglib-2.0.so.0".as_ptr(), RTLD_NOW);
            let gobj = dlopen(c"libgobject-2.0.so.0".as_ptr(), RTLD_NOW);
            let gio = dlopen(c"libgio-2.0.so.0".as_ptr(), RTLD_NOW);
            assert!(!glib.is_null() && !gobj.is_null() && !gio.is_null());
            Self {
                g_main_context_new: sym(glib, c"g_main_context_new"),
                g_main_context_unref: sym(glib, c"g_main_context_unref"),
                g_main_context_push_thread_default: sym(
                    glib,
                    c"g_main_context_push_thread_default",
                ),
                g_main_context_pop_thread_default: sym(glib, c"g_main_context_pop_thread_default"),
                g_main_context_invoke_full: sym(glib, c"g_main_context_invoke_full"),
                g_main_loop_new: sym(glib, c"g_main_loop_new"),
                g_main_loop_run: sym(glib, c"g_main_loop_run"),
                g_main_loop_quit: sym(glib, c"g_main_loop_quit"),
                g_main_loop_unref: sym(glib, c"g_main_loop_unref"),
                g_error_free: sym(glib, c"g_error_free"),
                g_object_unref: sym(gobj, c"g_object_unref"),
                g_variant_type_new: sym(glib, c"g_variant_type_new"),
                g_variant_type_free: sym(glib, c"g_variant_type_free"),
                g_variant_builder_new: sym(glib, c"g_variant_builder_new"),
                g_variant_builder_add_value: sym(glib, c"g_variant_builder_add_value"),
                g_variant_builder_end: sym(glib, c"g_variant_builder_end"),
                g_variant_builder_unref: sym(glib, c"g_variant_builder_unref"),
                g_variant_new_string: sym(glib, c"g_variant_new_string"),
                g_variant_new_object_path: sym(glib, c"g_variant_new_object_path"),
                g_variant_new_boolean: sym(glib, c"g_variant_new_boolean"),
                g_variant_new_uint32: sym(glib, c"g_variant_new_uint32"),
                g_variant_new_uint64: sym(glib, c"g_variant_new_uint64"),
                g_variant_new_handle: sym(glib, c"g_variant_new_handle"),
                g_variant_new_variant: sym(glib, c"g_variant_new_variant"),
                g_variant_new_dict_entry: sym(glib, c"g_variant_new_dict_entry"),
                g_variant_new_tuple: sym(glib, c"g_variant_new_tuple"),
                g_variant_new_array: sym(glib, c"g_variant_new_array"),
                g_variant_new_fixed_array: sym(glib, c"g_variant_new_fixed_array"),
                g_variant_unref: sym(glib, c"g_variant_unref"),
                g_variant_n_children: sym(glib, c"g_variant_n_children"),
                g_variant_get_child_value: sym(glib, c"g_variant_get_child_value"),
                g_variant_get_boolean: sym(glib, c"g_variant_get_boolean"),
                g_variant_get_uint32: sym(glib, c"g_variant_get_uint32"),
                g_variant_get_string: sym(glib, c"g_variant_get_string"),
                g_variant_get_fixed_array: sym(glib, c"g_variant_get_fixed_array"),
                g_variant_lookup_value: sym(glib, c"g_variant_lookup_value"),
                g_dbus_connection_new_for_address_sync: sym(
                    gio,
                    c"g_dbus_connection_new_for_address_sync",
                ),
                g_dbus_connection_call_sync: sym(gio, c"g_dbus_connection_call_sync"),
                g_dbus_connection_register_object: sym(gio, c"g_dbus_connection_register_object"),
                g_dbus_connection_unregister_object: sym(
                    gio,
                    c"g_dbus_connection_unregister_object",
                ),
                g_dbus_connection_emit_signal: sym(gio, c"g_dbus_connection_emit_signal"),
                g_dbus_connection_close_sync: sym(gio, c"g_dbus_connection_close_sync"),
                g_dbus_node_info_new_for_xml: sym(gio, c"g_dbus_node_info_new_for_xml"),
                g_dbus_node_info_lookup_interface: sym(gio, c"g_dbus_node_info_lookup_interface"),
                g_dbus_node_info_unref: sym(gio, c"g_dbus_node_info_unref"),
                g_dbus_method_invocation_return_value: sym(
                    gio,
                    c"g_dbus_method_invocation_return_value",
                ),
                g_dbus_method_invocation_return_value_with_unix_fd_list: sym(
                    gio,
                    c"g_dbus_method_invocation_return_value_with_unix_fd_list",
                ),
                g_dbus_method_invocation_return_dbus_error: sym(
                    gio,
                    c"g_dbus_method_invocation_return_dbus_error",
                ),
                g_unix_fd_list_new_from_array: sym(gio, c"g_unix_fd_list_new_from_array"),
            }
        }
    }
}
