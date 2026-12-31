//! In-process D-Bus mock daemon over `libgio-2.0.so.0` + a private `dbus-daemon` for testing
//! Linux Step 5d services (`org.freedesktop.secrets`, `org.freedesktop.login1`,
//! `org.freedesktop.portal.Desktop`, `org.freedesktop.portal.Documents`) with zero external
//! desktop daemons or extra crates.

use std::{
    collections::BTreeMap,
    ffi::{c_char, c_int, c_void, CStr, CString},
    fs,
    io::{BufRead, BufReader},
    os::fd::{FromRawFd, OwnedFd},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr,
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

const RTLD_NOW: c_int = 2;
const G_DBUS_CONN_AUTH_CLIENT: u32 = 1 << 0;
const G_DBUS_CONN_MESSAGE_BUS: u32 = 1 << 3;
const G_DBUS_CALL_NONE: u32 = 0;

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

type GSourceFunc = unsafe extern "C" fn(*mut c_void) -> c_int;
type GDestroyNotify = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct GDBusInterfaceVTable {
    method_call: Option<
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
    get_property: Option<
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
    set_property: Option<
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
    padding: [*mut c_void; 8],
}

unsafe extern "C" {
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn pipe(fds: *mut c_int) -> c_int;
}

unsafe fn sym<T: Copy>(lib: *mut c_void, name: &CStr) -> T {
    let p = unsafe { dlsym(lib, name.as_ptr()) };
    assert!(!p.is_null(), "missing symbol {}", name.to_string_lossy());
    unsafe { std::mem::transmute_copy(&p) }
}

#[derive(Clone, Copy)]
struct GioServerApi {
    g_main_context_new: unsafe extern "C" fn() -> *mut c_void,
    g_main_context_unref: unsafe extern "C" fn(*mut c_void),
    g_main_context_push_thread_default: unsafe extern "C" fn(*mut c_void),
    g_main_context_pop_thread_default: unsafe extern "C" fn(*mut c_void),
    g_main_context_invoke_full: unsafe extern "C" fn(
        *mut c_void,
        c_int,
        Option<GSourceFunc>,
        *mut c_void,
        Option<GDestroyNotify>,
    ),
    g_main_loop_new: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
    g_main_loop_run: unsafe extern "C" fn(*mut c_void),
    g_main_loop_quit: unsafe extern "C" fn(*mut c_void),
    g_main_loop_unref: unsafe extern "C" fn(*mut c_void),
    g_error_free: unsafe extern "C" fn(*mut GError),
    g_object_unref: unsafe extern "C" fn(*mut c_void),
    g_variant_type_new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    g_variant_type_free: unsafe extern "C" fn(*mut c_void),
    g_variant_builder_new: unsafe extern "C" fn(*const c_void) -> *mut c_void,
    g_variant_builder_add_value: unsafe extern "C" fn(*mut c_void, *mut c_void),
    g_variant_builder_end: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    g_variant_builder_unref: unsafe extern "C" fn(*mut c_void),
    g_variant_new_string: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    g_variant_new_object_path: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    g_variant_new_boolean: unsafe extern "C" fn(c_int) -> *mut c_void,
    g_variant_new_uint32: unsafe extern "C" fn(u32) -> *mut c_void,
    g_variant_new_uint64: unsafe extern "C" fn(u64) -> *mut c_void,
    g_variant_new_handle: unsafe extern "C" fn(i32) -> *mut c_void,
    g_variant_new_variant: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    g_variant_new_dict_entry: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    g_variant_new_tuple: unsafe extern "C" fn(*const *mut c_void, usize) -> *mut c_void,
    g_variant_new_array:
        unsafe extern "C" fn(*const c_void, *const *mut c_void, usize) -> *mut c_void,
    g_variant_new_fixed_array:
        unsafe extern "C" fn(*const c_void, *const c_void, usize, usize) -> *mut c_void,
    g_variant_unref: unsafe extern "C" fn(*mut c_void),
    g_variant_n_children: unsafe extern "C" fn(*mut c_void) -> usize,
    g_variant_get_child_value: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    g_variant_get_boolean: unsafe extern "C" fn(*mut c_void) -> c_int,
    g_variant_get_string: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    g_variant_get_fixed_array:
        unsafe extern "C" fn(*mut c_void, *mut usize, usize) -> *const c_void,
    g_variant_lookup_value:
        unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void) -> *mut c_void,
    g_dbus_connection_new_for_address_sync: unsafe extern "C" fn(
        *const c_char,
        u32,
        *mut c_void,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
    g_dbus_connection_call_sync: unsafe extern "C" fn(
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
    g_dbus_connection_register_object: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *mut c_void,
        *const GDBusInterfaceVTable,
        *mut c_void,
        Option<GDestroyNotify>,
        *mut *mut GError,
    ) -> u32,
    g_dbus_connection_unregister_object: unsafe extern "C" fn(*mut c_void, u32) -> c_int,
    g_dbus_connection_emit_signal: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
        *mut *mut GError,
    ) -> c_int,
    g_dbus_connection_close_sync:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int,
    g_dbus_node_info_new_for_xml:
        unsafe extern "C" fn(*const c_char, *mut *mut GError) -> *mut c_void,
    g_dbus_node_info_lookup_interface:
        unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    g_dbus_node_info_unref: unsafe extern "C" fn(*mut c_void),
    g_dbus_method_invocation_return_value: unsafe extern "C" fn(*mut c_void, *mut c_void),
    g_dbus_method_invocation_return_value_with_unix_fd_list:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
    g_dbus_method_invocation_return_dbus_error:
        unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
    g_unix_fd_list_new_from_array: unsafe extern "C" fn(*const c_int, c_int) -> *mut c_void,
}

unsafe impl Send for GioServerApi {}
unsafe impl Sync for GioServerApi {}

impl GioServerApi {
    fn load() -> Self {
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

const MOCK_XML: &CStr = c"<node>
  <interface name='org.freedesktop.login1.Manager'>
    <method name='Inhibit'>
      <arg type='s' name='what' direction='in'/>
      <arg type='s' name='who' direction='in'/>
      <arg type='s' name='why' direction='in'/>
      <arg type='s' name='mode' direction='in'/>
      <arg type='h' name='pipe_fd' direction='out'/>
    </method>
    <signal name='PrepareForSleep'>
      <arg type='b' name='start'/>
    </signal>
  </interface>
  <interface name='org.freedesktop.portal.FileChooser'>
    <method name='OpenFile'>
      <arg type='s' name='parent_window' direction='in'/>
      <arg type='s' name='title' direction='in'/>
      <arg type='a{sv}' name='options' direction='in'/>
      <arg type='o' name='handle' direction='out'/>
    </method>
    <method name='SaveFile'>
      <arg type='s' name='parent_window' direction='in'/>
      <arg type='s' name='title' direction='in'/>
      <arg type='a{sv}' name='options' direction='in'/>
      <arg type='o' name='handle' direction='out'/>
    </method>
  </interface>
  <interface name='org.freedesktop.portal.Request'>
    <method name='Close'/>
    <signal name='Response'>
      <arg type='u' name='response'/>
      <arg type='a{sv}' name='results'/>
    </signal>
  </interface>
  <interface name='org.freedesktop.portal.Documents'>
    <method name='AddFull'>
      <arg type='ah' name='o_path_fds' direction='in'/>
      <arg type='u' name='flags' direction='in'/>
      <arg type='s' name='app_id' direction='in'/>
      <arg type='as' name='permissions' direction='in'/>
      <arg type='as' name='doc_ids' direction='out'/>
      <arg type='a{sv}' name='extra_out' direction='out'/>
    </method>
    <method name='Info'>
      <arg type='s' name='doc_id' direction='in'/>
      <arg type='s' name='path' direction='out'/>
      <arg type='a{sv}' name='apps' direction='out'/>
    </method>
  </interface>
  <interface name='org.freedesktop.Secret.Service'>
    <method name='OpenSession'>
      <arg type='s' name='algorithm' direction='in'/>
      <arg type='v' name='input' direction='in'/>
      <arg type='v' name='output' direction='out'/>
      <arg type='o' name='result' direction='out'/>
    </method>
    <method name='ReadAlias'>
      <arg type='s' name='name' direction='in'/>
      <arg type='o' name='collection' direction='out'/>
    </method>
    <method name='SearchItems'>
      <arg type='a{ss}' name='attributes' direction='in'/>
      <arg type='ao' name='unlocked' direction='out'/>
      <arg type='ao' name='locked' direction='out'/>
    </method>
    <method name='GetSecrets'>
      <arg type='ao' name='items' direction='in'/>
      <arg type='o' name='session' direction='in'/>
      <arg type='a{o(oayays)}' name='secrets' direction='out'/>
    </method>
    <method name='Unlock'>
      <arg type='ao' name='objects' direction='in'/>
      <arg type='ao' name='unlocked' direction='out'/>
      <arg type='o' name='prompt' direction='out'/>
    </method>
    <property name='Collections' type='ao' access='read'/>
  </interface>
  <interface name='org.freedesktop.Secret.Collection'>
    <method name='SearchItems'>
      <arg type='a{ss}' name='attributes' direction='in'/>
      <arg type='ao' name='results' direction='out'/>
    </method>
    <method name='CreateItem'>
      <arg type='a{sv}' name='properties' direction='in'/>
      <arg type='(oayays)' name='secret' direction='in'/>
      <arg type='b' name='replace' direction='in'/>
      <arg type='o' name='item' direction='out'/>
      <arg type='o' name='prompt' direction='out'/>
    </method>
    <property name='Items' type='ao' access='read'/>
    <property name='Label' type='s' access='read'/>
    <property name='Locked' type='b' access='read'/>
    <property name='Created' type='t' access='read'/>
    <property name='Modified' type='t' access='read'/>
  </interface>
  <interface name='org.freedesktop.Secret.Item'>
    <method name='GetSecret'>
      <arg type='o' name='session' direction='in'/>
      <arg type='(oayays)' name='secret' direction='out'/>
    </method>
    <method name='SetSecret'>
      <arg type='(oayays)' name='secret' direction='in'/>
    </method>
    <method name='Delete'>
      <arg type='o' name='prompt' direction='out'/>
    </method>
    <property name='Locked' type='b' access='read'/>
    <property name='Attributes' type='a{ss}' access='read'/>
    <property name='Label' type='s' access='read'/>
    <property name='Type' type='s' access='read'/>
    <property name='Created' type='t' access='read'/>
    <property name='Modified' type='t' access='read'/>
  </interface>
  <interface name='org.freedesktop.Secret.Session'>
    <method name='Close'/>
  </interface>
  <interface name='org.freedesktop.Secret.Prompt'>
    <method name='Prompt'>
      <arg type='s' name='window_id' direction='in'/>
    </method>
    <method name='Dismiss'/>
    <signal name='Completed'>
      <arg type='b' name='dismissed'/>
      <arg type='v' name='result'/>
    </signal>
  </interface>
</node>";

struct SecretEntry {
    path: String,
    reg_id: u32,
    label: String,
    attrs: BTreeMap<String, String>,
    value: Vec<u8>,
    content_type: String,
}

struct MockState {
    item_iface: *mut c_void,
    next_item_id: u64,
    next_doc_id: u64,
    items: BTreeMap<String, SecretEntry>,
    docs: BTreeMap<String, String>,
    inhibit_readers: Vec<OwnedFd>,
    inhibit_count: usize,
    portal_paths: Vec<PathBuf>,
    portal_cancel: bool,
    collection_locked: bool,
    unlock_blocks: bool,
    unlock_calls: usize,
    prompt_dismissed: usize,
    last_portal_parent: String,
    last_doc_add_flags: u32,
}

unsafe impl Send for MockState {}

struct CallbackCtx {
    api: GioServerApi,
    ctx: *mut c_void,
    state: Arc<Mutex<MockState>>,
}

unsafe fn gvar_string(api: GioServerApi, v: *mut c_void) -> String {
    let mut len = 0usize;
    let p = (api.g_variant_get_string)(v, &mut len);
    if p.is_null() {
        return String::new();
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), len)).into_owned()
}

unsafe fn gvar_bytes(api: GioServerApi, v: *mut c_void) -> Vec<u8> {
    let mut len = 0usize;
    let p = (api.g_variant_get_fixed_array)(v, &mut len, 1);
    if p.is_null() || len == 0 {
        return Vec::new();
    }
    std::slice::from_raw_parts(p.cast::<u8>(), len).to_vec()
}

unsafe fn read_str_dict(api: GioServerApi, dict: *mut c_void) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let n = (api.g_variant_n_children)(dict);
    for i in 0..n {
        let entry = (api.g_variant_get_child_value)(dict, i);
        let k = (api.g_variant_get_child_value)(entry, 0);
        let v = (api.g_variant_get_child_value)(entry, 1);
        out.insert(gvar_string(api, k), gvar_string(api, v));
        (api.g_variant_unref)(k);
        (api.g_variant_unref)(v);
        (api.g_variant_unref)(entry);
    }
    out
}

unsafe fn make_secret_tuple(
    api: GioServerApi,
    session: &CStr,
    value: &[u8],
    content_type: &str,
) -> *mut c_void {
    let sess_v = (api.g_variant_new_object_path)(session.as_ptr());
    let y_ty = (api.g_variant_type_new)(c"y".as_ptr());
    let params_v = (api.g_variant_new_fixed_array)(y_ty, ptr::null(), 0, 1);
    let val_v = (api.g_variant_new_fixed_array)(y_ty, value.as_ptr().cast(), value.len(), 1);
    (api.g_variant_type_free)(y_ty);
    let ct_c =
        CString::new(content_type).unwrap_or_else(|_| c"application/octet-stream".to_owned());
    let ct_v = (api.g_variant_new_string)(ct_c.as_ptr());
    let parts = [sess_v, params_v, val_v, ct_v];
    (api.g_variant_new_tuple)(parts.as_ptr(), parts.len())
}

unsafe fn make_obj_path_array(api: GioServerApi, paths: &[&str]) -> *mut c_void {
    let o_ty = (api.g_variant_type_new)(c"o".as_ptr());
    let elems: Vec<*mut c_void> = paths
        .iter()
        .map(|p| {
            let c = CString::new(*p).unwrap();
            (api.g_variant_new_object_path)(c.as_ptr())
        })
        .collect();
    let arr = (api.g_variant_new_array)(o_ty, elems.as_ptr(), elems.len());
    (api.g_variant_type_free)(o_ty);
    arr
}

unsafe fn make_empty_sv_dict(api: GioServerApi) -> *mut c_void {
    let ty = (api.g_variant_type_new)(c"a{sv}".as_ptr());
    let b = (api.g_variant_builder_new)(ty);
    (api.g_variant_type_free)(ty);
    let out = (api.g_variant_builder_end)(b);
    (api.g_variant_builder_unref)(b);
    out
}

const ITEM_VTABLE: GDBusInterfaceVTable = GDBusInterfaceVTable {
    method_call: Some(on_method_call),
    get_property: Some(on_get_property),
    set_property: None,
    padding: [ptr::null_mut(); 8],
};

struct DeferredPortalReply {
    api: GioServerApi,
    conn: *mut c_void,
    req_path: CString,
    uris: Vec<String>,
    cancel: bool,
}

unsafe extern "C" fn emit_portal_response(data: *mut c_void) -> c_int {
    let info = unsafe { Box::from_raw(data.cast::<DeferredPortalReply>()) };
    let api = info.api;
    unsafe {
        let code = (api.g_variant_new_uint32)(if info.cancel { 1 } else { 0 });
        let dict_ty = (api.g_variant_type_new)(c"a{sv}".as_ptr());
        let builder = (api.g_variant_builder_new)(dict_ty);
        (api.g_variant_type_free)(dict_ty);
        if !info.cancel {
            let s_ty = (api.g_variant_type_new)(c"s".as_ptr());
            let uri_vals: Vec<*mut c_void> = info
                .uris
                .iter()
                .map(|u| {
                    let c = CString::new(u.as_str()).unwrap();
                    (api.g_variant_new_string)(c.as_ptr())
                })
                .collect();
            let arr = (api.g_variant_new_array)(s_ty, uri_vals.as_ptr(), uri_vals.len());
            (api.g_variant_type_free)(s_ty);
            let k = (api.g_variant_new_string)(c"uris".as_ptr());
            let v = (api.g_variant_new_variant)(arr);
            let entry = (api.g_variant_new_dict_entry)(k, v);
            (api.g_variant_builder_add_value)(builder, entry);
        }
        let dict = (api.g_variant_builder_end)(builder);
        (api.g_variant_builder_unref)(builder);
        let parts = [code, dict];
        let params = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
        let _ = (api.g_dbus_connection_emit_signal)(
            info.conn,
            ptr::null(),
            info.req_path.as_ptr(),
            c"org.freedesktop.portal.Request".as_ptr(),
            c"Response".as_ptr(),
            params,
            ptr::null_mut(),
        );
    }
    0
}

unsafe extern "C" fn on_method_call(
    conn: *mut c_void,
    sender: *const c_char,
    object_path: *const c_char,
    iface: *const c_char,
    method: *const c_char,
    params: *mut c_void,
    invocation: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { &*user_data.cast::<CallbackCtx>() };
    let api = cb.api;
    let iface_s = unsafe { CStr::from_ptr(iface) }.to_str().unwrap_or("");
    let method_s = unsafe { CStr::from_ptr(method) }.to_str().unwrap_or("");
    let path_s = unsafe { CStr::from_ptr(object_path) }
        .to_str()
        .unwrap_or("");
    let sender_s = unsafe { CStr::from_ptr(sender) }.to_str().unwrap_or("");

    unsafe {
        match (iface_s, method_s) {
            ("org.freedesktop.login1.Manager", "Inhibit") => {
                let mut fds = [0 as c_int; 2];
                assert_eq!(pipe(fds.as_mut_ptr()), 0);
                let fd_list = (api.g_unix_fd_list_new_from_array)(&fds[1], 1);
                // `g_unix_fd_list_new_from_array` takes ownership of `fds[1]`.
                let reader = OwnedFd::from_raw_fd(fds[0]);
                {
                    let mut st = cb.state.lock().unwrap();
                    st.inhibit_count += 1;
                    st.inhibit_readers.push(reader);
                }
                let h = (api.g_variant_new_handle)(0);
                let ret = (api.g_variant_new_tuple)(&h, 1);
                (api.g_dbus_method_invocation_return_value_with_unix_fd_list)(
                    invocation, ret, fd_list,
                );
                (api.g_object_unref)(fd_list);
            }
            ("org.freedesktop.portal.FileChooser", "OpenFile" | "SaveFile") => {
                let opts = (api.g_variant_get_child_value)(params, 2);
                let tok_v =
                    (api.g_variant_lookup_value)(opts, c"handle_token".as_ptr(), ptr::null());
                let token = if tok_v.is_null() {
                    "tok".to_owned()
                } else {
                    let s = gvar_string(api, tok_v);
                    (api.g_variant_unref)(tok_v);
                    s
                };
                (api.g_variant_unref)(opts);
                let sender_clean: String = sender_s
                    .trim_start_matches(':')
                    .chars()
                    .map(|c| if c == '.' { '_' } else { c })
                    .collect();
                let req_path =
                    format!("/org/freedesktop/portal/desktop/request/{sender_clean}/{token}");
                let req_c = CString::new(req_path.as_str()).unwrap();
                let o = (api.g_variant_new_object_path)(req_c.as_ptr());
                let ret = (api.g_variant_new_tuple)(&o, 1);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);

                let (uris, cancel) = {
                    let st = cb.state.lock().unwrap();
                    let uris = st
                        .portal_paths
                        .iter()
                        .map(|p| format!("file://{}", p.display()))
                        .collect();
                    (uris, st.portal_cancel)
                };
                let payload = Box::into_raw(Box::new(DeferredPortalReply {
                    api,
                    conn,
                    req_path: req_c,
                    uris,
                    cancel,
                }))
                .cast::<c_void>();
                (api.g_main_context_invoke_full)(
                    cb.ctx,
                    0,
                    Some(emit_portal_response),
                    payload,
                    None,
                );
            }
            ("org.freedesktop.portal.Documents", "AddFull") => {
                let doc_id = {
                    let mut st = cb.state.lock().unwrap();
                    st.next_doc_id += 1;
                    let id = format!("doc{:x}", st.next_doc_id);
                    st.docs.insert(id.clone(), "/mock".into());
                    id
                };
                let s_ty = (api.g_variant_type_new)(c"s".as_ptr());
                let id_c = CString::new(doc_id).unwrap();
                let id_v = (api.g_variant_new_string)(id_c.as_ptr());
                let ids_arr = (api.g_variant_new_array)(s_ty, &id_v, 1);
                (api.g_variant_type_free)(s_ty);
                let extra = make_empty_sv_dict(api);
                let parts = [ids_arr, extra];
                let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.portal.Documents", "Info") => {
                let id_v = (api.g_variant_get_child_value)(params, 0);
                let id = gvar_string(api, id_v);
                (api.g_variant_unref)(id_v);
                let known = cb.state.lock().unwrap().docs.get(&id).cloned();
                if let Some(p) = known {
                    let pc = CString::new(p).unwrap();
                    let pv = (api.g_variant_new_string)(pc.as_ptr());
                    let apps = make_empty_sv_dict(api);
                    let parts = [pv, apps];
                    let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                    (api.g_dbus_method_invocation_return_value)(invocation, ret);
                } else {
                    (api.g_dbus_method_invocation_return_dbus_error)(
                        invocation,
                        c"org.freedesktop.portal.Error.NotFound".as_ptr(),
                        c"unknown doc id".as_ptr(),
                    );
                }
            }
            ("org.freedesktop.Secret.Service", "OpenSession") => {
                let alg_v = (api.g_variant_get_child_value)(params, 0);
                let alg = gvar_string(api, alg_v);
                (api.g_variant_unref)(alg_v);
                if alg != "plain" {
                    (api.g_dbus_method_invocation_return_dbus_error)(
                        invocation,
                        c"org.freedesktop.DBus.Error.NotSupported".as_ptr(),
                        c"use plain session".as_ptr(),
                    );
                    return;
                }
                let out_v = (api.g_variant_new_variant)((api.g_variant_new_string)(c"".as_ptr()));
                let sess_o = (api.g_variant_new_object_path)(
                    c"/org/freedesktop/secrets/session/s1".as_ptr(),
                );
                let parts = [out_v, sess_o];
                let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Service", "ReadAlias") => {
                let name_v = (api.g_variant_get_child_value)(params, 0);
                let name = gvar_string(api, name_v);
                (api.g_variant_unref)(name_v);
                let target = if name == "default" {
                    c"/org/freedesktop/secrets/collection/default"
                } else {
                    c"/"
                };
                let o = (api.g_variant_new_object_path)(target.as_ptr());
                let ret = (api.g_variant_new_tuple)(&o, 1);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Service", "SearchItems") => {
                let attrs_v = (api.g_variant_get_child_value)(params, 0);
                let query = read_str_dict(api, attrs_v);
                (api.g_variant_unref)(attrs_v);
                let matched: Vec<String> = {
                    let st = cb.state.lock().unwrap();
                    st.items
                        .values()
                        .filter(|it| query.iter().all(|(k, v)| it.attrs.get(k) == Some(v)))
                        .map(|it| it.path.clone())
                        .collect()
                };
                let refs: Vec<&str> = matched.iter().map(String::as_str).collect();
                let unlocked = make_obj_path_array(api, &refs);
                let locked = make_obj_path_array(api, &[]);
                let parts = [unlocked, locked];
                let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Service", "GetSecrets") => {
                let items_v = (api.g_variant_get_child_value)(params, 0);
                let n = (api.g_variant_n_children)(items_v);
                let dict_ty = (api.g_variant_type_new)(c"a{o(oayays)}".as_ptr());
                let b = (api.g_variant_builder_new)(dict_ty);
                (api.g_variant_type_free)(dict_ty);
                let st = cb.state.lock().unwrap();
                for i in 0..n {
                    let p_v = (api.g_variant_get_child_value)(items_v, i);
                    let p = gvar_string(api, p_v);
                    (api.g_variant_unref)(p_v);
                    if let Some(entry) = st.items.get(&p) {
                        let pc = CString::new(p.as_str()).unwrap();
                        let k = (api.g_variant_new_object_path)(pc.as_ptr());
                        let v = make_secret_tuple(
                            api,
                            c"/org/freedesktop/secrets/session/s1",
                            &entry.value,
                            &entry.content_type,
                        );
                        let de = (api.g_variant_new_dict_entry)(k, v);
                        (api.g_variant_builder_add_value)(b, de);
                    }
                }
                drop(st);
                (api.g_variant_unref)(items_v);
                let dict = (api.g_variant_builder_end)(b);
                (api.g_variant_builder_unref)(b);
                let ret = (api.g_variant_new_tuple)(&dict, 1);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Service", "Unlock") => {
                let objs_v = (api.g_variant_get_child_value)(params, 0);
                let blocks = {
                    let mut st = cb.state.lock().unwrap();
                    st.unlock_calls += 1;
                    if !st.unlock_blocks {
                        st.collection_locked = false;
                    }
                    st.unlock_blocks
                };
                if blocks {
                    (api.g_variant_unref)(objs_v);
                    let empty = make_obj_path_array(api, &[]);
                    let prompt = (api.g_variant_new_object_path)(
                        c"/org/freedesktop/secrets/prompt/p1".as_ptr(),
                    );
                    let parts = [empty, prompt];
                    let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                    (api.g_dbus_method_invocation_return_value)(invocation, ret);
                } else {
                    let prompt = (api.g_variant_new_object_path)(c"/".as_ptr());
                    let parts = [objs_v, prompt];
                    let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                    (api.g_dbus_method_invocation_return_value)(invocation, ret);
                }
            }
            ("org.freedesktop.Secret.Prompt", "Prompt") => {
                // Leave prompt open until `Dismiss` is called (tests B.11 cancellation).
                (api.g_dbus_method_invocation_return_value)(invocation, ptr::null_mut());
            }
            ("org.freedesktop.Secret.Prompt", "Dismiss") => {
                cb.state.lock().unwrap().prompt_dismissed += 1;
                (api.g_dbus_method_invocation_return_value)(invocation, ptr::null_mut());
                let dismissed = (api.g_variant_new_boolean)(1);
                let empty = make_obj_path_array(api, &[]);
                let empty_v = (api.g_variant_new_variant)(empty);
                let sig_parts = [dismissed, empty_v];
                let sig_params = (api.g_variant_new_tuple)(sig_parts.as_ptr(), 2);
                let mut err: *mut GError = ptr::null_mut();
                let _ = (api.g_dbus_connection_emit_signal)(
                    conn,
                    ptr::null(),
                    c"/org/freedesktop/secrets/prompt/p1".as_ptr(),
                    c"org.freedesktop.Secret.Prompt".as_ptr(),
                    c"Completed".as_ptr(),
                    sig_params,
                    &mut err,
                );
                if !err.is_null() {
                    (api.g_error_free)(err);
                }
            }
            ("org.freedesktop.Secret.Collection", "SearchItems") => {
                let attrs_v = (api.g_variant_get_child_value)(params, 0);
                let query = read_str_dict(api, attrs_v);
                (api.g_variant_unref)(attrs_v);
                let matched: Vec<String> = {
                    let st = cb.state.lock().unwrap();
                    st.items
                        .values()
                        .filter(|it| query.iter().all(|(k, v)| it.attrs.get(k) == Some(v)))
                        .map(|it| it.path.clone())
                        .collect()
                };
                let refs: Vec<&str> = matched.iter().map(String::as_str).collect();
                let arr = make_obj_path_array(api, &refs);
                let ret = (api.g_variant_new_tuple)(&arr, 1);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Collection", "CreateItem") => {
                if cb.state.lock().unwrap().collection_locked {
                    (api.g_dbus_method_invocation_return_dbus_error)(
                        invocation,
                        c"org.freedesktop.Secret.Error.IsLocked".as_ptr(),
                        c"collection is locked".as_ptr(),
                    );
                    return;
                }
                let props_v = (api.g_variant_get_child_value)(params, 0);
                let sec_v = (api.g_variant_get_child_value)(params, 1);
                let repl_v = (api.g_variant_get_child_value)(params, 2);
                let replace = (api.g_variant_get_boolean)(repl_v) != 0;
                (api.g_variant_unref)(repl_v);

                let lbl_v = (api.g_variant_lookup_value)(
                    props_v,
                    c"org.freedesktop.Secret.Item.Label".as_ptr(),
                    ptr::null(),
                );
                let label = if lbl_v.is_null() {
                    String::new()
                } else {
                    let s = gvar_string(api, lbl_v);
                    (api.g_variant_unref)(lbl_v);
                    s
                };
                let attrs_v = (api.g_variant_lookup_value)(
                    props_v,
                    c"org.freedesktop.Secret.Item.Attributes".as_ptr(),
                    ptr::null(),
                );
                let attrs = if attrs_v.is_null() {
                    BTreeMap::new()
                } else {
                    let map = read_str_dict(api, attrs_v);
                    (api.g_variant_unref)(attrs_v);
                    map
                };
                (api.g_variant_unref)(props_v);

                let val_v = (api.g_variant_get_child_value)(sec_v, 2);
                let ct_v = (api.g_variant_get_child_value)(sec_v, 3);
                let value = gvar_bytes(api, val_v);
                let content_type = gvar_string(api, ct_v);
                (api.g_variant_unref)(val_v);
                (api.g_variant_unref)(ct_v);
                (api.g_variant_unref)(sec_v);

                let mut st = cb.state.lock().unwrap();
                let existing_path = if replace {
                    st.items
                        .values()
                        .find(|it| it.attrs == attrs)
                        .map(|it| it.path.clone())
                } else {
                    None
                };
                let item_path = if let Some(p) = existing_path {
                    if let Some(entry) = st.items.get_mut(&p) {
                        entry.label = label;
                        entry.value = value;
                        entry.content_type = content_type;
                    }
                    p
                } else {
                    st.next_item_id += 1;
                    let p = format!(
                        "/org/freedesktop/secrets/collection/default/i{}",
                        st.next_item_id
                    );
                    let pc = CString::new(p.as_str()).unwrap();
                    let mut err: *mut GError = ptr::null_mut();
                    let reg_id = (api.g_dbus_connection_register_object)(
                        conn,
                        pc.as_ptr(),
                        st.item_iface,
                        &ITEM_VTABLE,
                        user_data,
                        None,
                        &mut err,
                    );
                    assert_ne!(reg_id, 0, "register secret item object failed");
                    st.items.insert(
                        p.clone(),
                        SecretEntry {
                            path: p.clone(),
                            reg_id,
                            label,
                            attrs,
                            value,
                            content_type,
                        },
                    );
                    p
                };
                drop(st);

                let pc = CString::new(item_path).unwrap();
                let item_o = (api.g_variant_new_object_path)(pc.as_ptr());
                let prompt_o = (api.g_variant_new_object_path)(c"/".as_ptr());
                let parts = [item_o, prompt_o];
                let ret = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Item", "GetSecret") => {
                if cb.state.lock().unwrap().collection_locked {
                    (api.g_dbus_method_invocation_return_dbus_error)(
                        invocation,
                        c"org.freedesktop.Secret.Error.IsLocked".as_ptr(),
                        c"item is locked".as_ptr(),
                    );
                    return;
                }
                let entry = cb
                    .state
                    .lock()
                    .unwrap()
                    .items
                    .get(path_s)
                    .map(|e| (e.value.clone(), e.content_type.clone()));
                let Some((val, ct)) = entry else {
                    (api.g_dbus_method_invocation_return_dbus_error)(
                        invocation,
                        c"org.freedesktop.Secret.Error.NoSuchObject".as_ptr(),
                        c"missing item".as_ptr(),
                    );
                    return;
                };
                let tup = make_secret_tuple(api, c"/org/freedesktop/secrets/session/s1", &val, &ct);
                let ret = (api.g_variant_new_tuple)(&tup, 1);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Item", "SetSecret") => {
                let sec_v = (api.g_variant_get_child_value)(params, 0);
                let val_v = (api.g_variant_get_child_value)(sec_v, 2);
                let ct_v = (api.g_variant_get_child_value)(sec_v, 3);
                let value = gvar_bytes(api, val_v);
                let content_type = gvar_string(api, ct_v);
                (api.g_variant_unref)(val_v);
                (api.g_variant_unref)(ct_v);
                (api.g_variant_unref)(sec_v);
                if let Some(entry) = cb.state.lock().unwrap().items.get_mut(path_s) {
                    entry.value = value;
                    entry.content_type = content_type;
                }
                (api.g_dbus_method_invocation_return_value)(invocation, ptr::null_mut());
            }
            ("org.freedesktop.Secret.Item", "Delete") => {
                let removed = cb.state.lock().unwrap().items.remove(path_s);
                if let Some(entry) = removed {
                    (api.g_dbus_connection_unregister_object)(conn, entry.reg_id);
                }
                let prompt_o = (api.g_variant_new_object_path)(c"/".as_ptr());
                let ret = (api.g_variant_new_tuple)(&prompt_o, 1);
                (api.g_dbus_method_invocation_return_value)(invocation, ret);
            }
            ("org.freedesktop.Secret.Session", "Close")
            | ("org.freedesktop.portal.Request", "Close") => {
                (api.g_dbus_method_invocation_return_value)(invocation, ptr::null_mut());
            }
            _ => {
                (api.g_dbus_method_invocation_return_dbus_error)(
                    invocation,
                    c"org.freedesktop.DBus.Error.UnknownMethod".as_ptr(),
                    c"unknown method".as_ptr(),
                );
            }
        }
    }
}

unsafe extern "C" fn on_get_property(
    _conn: *mut c_void,
    _sender: *const c_char,
    object_path: *const c_char,
    iface: *const c_char,
    prop: *const c_char,
    _err: *mut *mut GError,
    user_data: *mut c_void,
) -> *mut c_void {
    let cb = unsafe { &*user_data.cast::<CallbackCtx>() };
    let api = cb.api;
    let iface_s = unsafe { CStr::from_ptr(iface) }.to_str().unwrap_or("");
    let prop_s = unsafe { CStr::from_ptr(prop) }.to_str().unwrap_or("");
    let path_s = unsafe { CStr::from_ptr(object_path) }
        .to_str()
        .unwrap_or("");

    unsafe {
        match (iface_s, prop_s) {
            ("org.freedesktop.Secret.Service", "Collections") => {
                make_obj_path_array(api, &["/org/freedesktop/secrets/collection/default"])
            }
            ("org.freedesktop.Secret.Collection", "Items") => {
                let paths: Vec<String> = cb.state.lock().unwrap().items.keys().cloned().collect();
                let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
                make_obj_path_array(api, &refs)
            }
            ("org.freedesktop.Secret.Collection", "Label") => {
                (api.g_variant_new_string)(c"Default".as_ptr())
            }
            ("org.freedesktop.Secret.Collection", "Locked")
            | ("org.freedesktop.Secret.Item", "Locked") => {
                let locked = cb.state.lock().unwrap().collection_locked;
                (api.g_variant_new_boolean)(c_int::from(locked))
            }
            ("org.freedesktop.Secret.Collection", "Created" | "Modified")
            | ("org.freedesktop.Secret.Item", "Created" | "Modified") => {
                (api.g_variant_new_uint64)(1)
            }
            ("org.freedesktop.Secret.Item", "Label") => {
                let lbl = cb
                    .state
                    .lock()
                    .unwrap()
                    .items
                    .get(path_s)
                    .map(|e| e.label.clone())
                    .unwrap_or_default();
                let c = CString::new(lbl).unwrap();
                (api.g_variant_new_string)(c.as_ptr())
            }
            ("org.freedesktop.Secret.Item", "Type") => {
                (api.g_variant_new_string)(c"org.freedesktop.Secret.Generic".as_ptr())
            }
            ("org.freedesktop.Secret.Item", "Attributes") => {
                let attrs = cb
                    .state
                    .lock()
                    .unwrap()
                    .items
                    .get(path_s)
                    .map(|e| e.attrs.clone())
                    .unwrap_or_default();
                let ty = (api.g_variant_type_new)(c"a{ss}".as_ptr());
                let b = (api.g_variant_builder_new)(ty);
                (api.g_variant_type_free)(ty);
                for (k, v) in attrs {
                    let kc = CString::new(k).unwrap();
                    let vc = CString::new(v).unwrap();
                    let de = (api.g_variant_new_dict_entry)(
                        (api.g_variant_new_string)(kc.as_ptr()),
                        (api.g_variant_new_string)(vc.as_ptr()),
                    );
                    (api.g_variant_builder_add_value)(b, de);
                }
                let out = (api.g_variant_builder_end)(b);
                (api.g_variant_builder_unref)(b);
                out
            }
            _ => ptr::null_mut(),
        }
    }
}

struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}

pub struct PrivateDbusMock {
    pub address: String,
    api: GioServerApi,
    ctx: SendPtr,
    main_loop: SendPtr,
    conn: SendPtr,
    state: Arc<Mutex<MockState>>,
    thread: Option<JoinHandle<()>>,
    daemon: Child,
    _conf_dir: tempfile::TempDir,
}

impl PrivateDbusMock {
    pub fn start() -> Self {
        let conf_dir = tempfile::tempdir().expect("dbus temp dir");
        let conf_path = conf_dir.path().join("bus.conf");
        fs::write(
            &conf_path,
            r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>"#,
        )
        .expect("write dbus conf");

        let mut daemon = Command::new("dbus-daemon")
            .arg("--config-file")
            .arg(&conf_path)
            .arg("--print-address")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn dbus-daemon");
        let mut line = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut line)
            .expect("read dbus address");
        let address = line.trim().to_owned();
        assert!(!address.is_empty(), "empty dbus-daemon address");

        let api = GioServerApi::load();
        let (ready_tx, ready_rx) = mpsc::channel();
        let addr_clone = address.clone();

        let thread = thread::spawn(move || unsafe {
            let ctx = (api.g_main_context_new)();
            (api.g_main_context_push_thread_default)(ctx);
            let main_loop = (api.g_main_loop_new)(ctx, 0);

            let c_addr = CString::new(addr_clone.as_str()).unwrap();
            let mut err: *mut GError = ptr::null_mut();
            let conn = (api.g_dbus_connection_new_for_address_sync)(
                c_addr.as_ptr(),
                G_DBUS_CONN_AUTH_CLIENT | G_DBUS_CONN_MESSAGE_BUS,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut err,
            );
            if conn.is_null() {
                let msg = if !err.is_null() && !(*err).message.is_null() {
                    let s = CStr::from_ptr((*err).message)
                        .to_string_lossy()
                        .into_owned();
                    (api.g_error_free)(err);
                    s
                } else {
                    "null error".into()
                };
                panic!("mock dbus connect failed ({addr_clone}): {msg}");
            }

            let node = (api.g_dbus_node_info_new_for_xml)(MOCK_XML.as_ptr(), &mut err);
            assert!(!node.is_null(), "mock xml parse failed");

            let item_iface = (api.g_dbus_node_info_lookup_interface)(
                node,
                c"org.freedesktop.Secret.Item".as_ptr(),
            );
            let state = Arc::new(Mutex::new(MockState {
                item_iface,
                next_item_id: 0,
                next_doc_id: 0,
                items: BTreeMap::new(),
                docs: BTreeMap::new(),
                inhibit_readers: Vec::new(),
                inhibit_count: 0,
                portal_paths: Vec::new(),
                portal_cancel: false,
                collection_locked: false,
                unlock_blocks: false,
                unlock_calls: 0,
                prompt_dismissed: 0,
                last_portal_parent: String::new(),
                last_doc_add_flags: 0,
            }));

            let cb_ctx = Box::into_raw(Box::new(CallbackCtx {
                api,
                ctx,
                state: state.clone(),
            }));

            for (path, iface_name) in [
                (
                    c"/org/freedesktop/login1",
                    c"org.freedesktop.login1.Manager",
                ),
                (
                    c"/org/freedesktop/portal/desktop",
                    c"org.freedesktop.portal.FileChooser",
                ),
                (
                    c"/org/freedesktop/portal/documents",
                    c"org.freedesktop.portal.Documents",
                ),
                (
                    c"/org/freedesktop/secrets",
                    c"org.freedesktop.Secret.Service",
                ),
                (
                    c"/org/freedesktop/secrets/collection/default",
                    c"org.freedesktop.Secret.Collection",
                ),
                (
                    c"/org/freedesktop/secrets/session/s1",
                    c"org.freedesktop.Secret.Session",
                ),
                (
                    c"/org/freedesktop/secrets/prompt/p1",
                    c"org.freedesktop.Secret.Prompt",
                ),
            ] {
                let info = (api.g_dbus_node_info_lookup_interface)(node, iface_name.as_ptr());
                assert!(!info.is_null());
                let id = (api.g_dbus_connection_register_object)(
                    conn,
                    path.as_ptr(),
                    info,
                    &ITEM_VTABLE,
                    cb_ctx.cast(),
                    None,
                    &mut err,
                );
                assert_ne!(id, 0);
            }

            // Own logind + portals up front; tests toggle `org.freedesktop.secrets` explicitly.
            for bus_name in [
                c"org.freedesktop.login1",
                c"org.freedesktop.portal.Desktop",
                c"org.freedesktop.portal.Documents",
            ] {
                request_name(api, conn, bus_name);
            }

            let _ = ready_tx.send((SendPtr(ctx), SendPtr(main_loop), SendPtr(conn), state));
            (api.g_main_loop_run)(main_loop);

            let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
            (api.g_object_unref)(conn);
            (api.g_dbus_node_info_unref)(node);
            drop(Box::from_raw(cb_ctx));
            (api.g_main_loop_unref)(main_loop);
            (api.g_main_context_pop_thread_default)(ctx);
            (api.g_main_context_unref)(ctx);
        });

        let (ctx, main_loop, conn, state) = ready_rx.recv().expect("mock dbus startup");
        Self {
            address,
            api,
            ctx,
            main_loop,
            conn,
            state,
            thread: Some(thread),
            daemon,
            _conf_dir: conf_dir,
        }
    }

    pub fn enable_secret_service(&self) {
        unsafe { request_name(self.api, self.conn.0, c"org.freedesktop.secrets") };
    }

    #[allow(dead_code)]
    pub fn disable_secret_service(&self) {
        unsafe { release_name(self.api, self.conn.0, c"org.freedesktop.secrets") };
    }

    pub fn set_portal_paths(&self, paths: Vec<PathBuf>, cancel: bool) {
        let mut st = self.state.lock().unwrap();
        st.portal_paths = paths;
        st.portal_cancel = cancel;
    }

    pub fn set_collection_locked(&self, locked: bool) {
        self.state.lock().unwrap().collection_locked = locked;
    }

    pub fn set_unlock_blocks(&self, blocks: bool) {
        self.state.lock().unwrap().unlock_blocks = blocks;
    }

    pub fn unlock_count(&self) -> usize {
        self.state.lock().unwrap().unlock_calls
    }

    pub fn prompt_dismissed_count(&self) -> usize {
        self.state.lock().unwrap().prompt_dismissed
    }

    #[allow(dead_code)]
    pub fn last_portal_parent(&self) -> String {
        self.state.lock().unwrap().last_portal_parent.clone()
    }

    #[allow(dead_code)]
    pub fn last_doc_add_flags(&self) -> u32 {
        self.state.lock().unwrap().last_doc_add_flags
    }

    pub fn inhibit_count(&self) -> usize {
        self.state.lock().unwrap().inhibit_count
    }

    /// Returns `true` when every issued logind inhibitor FD has been closed by the client.
    pub fn all_inhibitors_released(&self) -> bool {
        use std::os::fd::AsRawFd;
        let st = self.state.lock().unwrap();
        for rd in &st.inhibit_readers {
            let mut buf = [0u8; 1];
            let mut pfd = libc_pollfd {
                fd: rd.as_raw_fd(),
                events: 0x0001 | 0x0010, // POLLIN | POLLHUP
                revents: 0,
            };
            let rc = unsafe { poll(&mut pfd, 1, 50) };
            if rc <= 0 || (pfd.revents & 0x0010) == 0 {
                return false;
            }
            let _ = &mut buf;
        }
        true
    }

    pub fn emit_prepare_for_sleep(&self, going_to_sleep: bool) {
        unsafe {
            let b = (self.api.g_variant_new_boolean)(c_int::from(going_to_sleep));
            let params = (self.api.g_variant_new_tuple)(&b, 1);
            let mut err: *mut GError = ptr::null_mut();
            let ok = (self.api.g_dbus_connection_emit_signal)(
                self.conn.0,
                ptr::null(),
                c"/org/freedesktop/login1".as_ptr(),
                c"org.freedesktop.login1.Manager".as_ptr(),
                c"PrepareForSleep".as_ptr(),
                params,
                &mut err,
            );
            if ok == 0 {
                let msg = if !err.is_null() && !(*err).message.is_null() {
                    let s = CStr::from_ptr((*err).message)
                        .to_string_lossy()
                        .into_owned();
                    (self.api.g_error_free)(err);
                    s
                } else {
                    "null error".into()
                };
                panic!("emit PrepareForSleep failed: {msg}");
            }
        }
    }

    pub fn registered_doc_count(&self) -> usize {
        self.state.lock().unwrap().docs.len()
    }
}

#[repr(C)]
struct libc_pollfd {
    fd: c_int,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn poll(fds: *mut libc_pollfd, nfds: usize, timeout: c_int) -> c_int;
}

unsafe fn request_name(api: GioServerApi, conn: *mut c_void, name: &CStr) {
    let n = (api.g_variant_new_string)(name.as_ptr());
    let f = (api.g_variant_new_uint32)(0);
    let parts = [n, f];
    let params = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
    let mut err: *mut GError = ptr::null_mut();
    let rep = (api.g_dbus_connection_call_sync)(
        conn,
        c"org.freedesktop.DBus".as_ptr(),
        c"/org/freedesktop/DBus".as_ptr(),
        c"org.freedesktop.DBus".as_ptr(),
        c"RequestName".as_ptr(),
        params,
        ptr::null(),
        G_DBUS_CALL_NONE,
        2_000,
        ptr::null_mut(),
        &mut err,
    );
    assert!(
        !rep.is_null(),
        "RequestName({}) failed",
        name.to_string_lossy()
    );
    (api.g_variant_unref)(rep);
}

#[allow(dead_code)]
unsafe fn release_name(api: GioServerApi, conn: *mut c_void, name: &CStr) {
    let n = (api.g_variant_new_string)(name.as_ptr());
    let params = (api.g_variant_new_tuple)(&n, 1);
    let mut err: *mut GError = ptr::null_mut();
    let rep = (api.g_dbus_connection_call_sync)(
        conn,
        c"org.freedesktop.DBus".as_ptr(),
        c"/org/freedesktop/DBus".as_ptr(),
        c"org.freedesktop.DBus".as_ptr(),
        c"ReleaseName".as_ptr(),
        params,
        ptr::null(),
        G_DBUS_CALL_NONE,
        2_000,
        ptr::null_mut(),
        &mut err,
    );
    if !rep.is_null() {
        (api.g_variant_unref)(rep);
    }
    if !err.is_null() {
        (api.g_error_free)(err);
    }
}

impl Drop for PrivateDbusMock {
    fn drop(&mut self) {
        unsafe extern "C" fn quit_cb(data: *mut c_void) -> c_int {
            let (api, lp) = *unsafe { Box::from_raw(data.cast::<(GioServerApi, *mut c_void)>()) };
            unsafe { (api.g_main_loop_quit)(lp) };
            0
        }
        let payload = Box::into_raw(Box::new((self.api, self.main_loop.0))).cast::<c_void>();
        unsafe {
            (self.api.g_main_context_invoke_full)(self.ctx.0, 0, Some(quit_cb), payload, None);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// Ensures no file under `root` contains `needle` (verifies absent Secret Service writes no plain
/// files anywhere under XDG data/cache/config).
pub fn dir_contains_bytes(root: &Path, needle: &[u8]) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(hit) = dir_contains_bytes(&p, needle) {
                return Some(hit);
            }
        } else if let Ok(bytes) = fs::read(&p) {
            if bytes.windows(needle.len()).any(|w| w == needle) {
                return Some(p);
            }
        }
    }
    None
}
