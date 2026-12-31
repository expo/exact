//! Linux XDG folders, `xdg-desktop-portal` file/folder pickers with persistent document grants,
//! and `inotify` watching (via `exact_service_files::HostFileService`) for compiled app code
//! (LLP 1279 step 5d, P12).

use super::linux_dbus::*;
use crate::app_code::{query_platform_main, DesktopPlatformMainSlot};
use base64::Engine;
use exact_service_files::{AppFolders, FileError, PickRequest, PickedBackend, PickedItem};
use serde_json::{json, Value as JsonValue};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{c_char, c_int, c_ulong, c_void, CStr, CString, OsString},
    fs,
    os::fd::{FromRawFd, IntoRawFd, OwnedFd},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
};

const PORTAL_BUS: &CStr = c"org.freedesktop.portal.Desktop";
const PORTAL_PATH: &CStr = c"/org/freedesktop/portal/desktop";
const FILE_CHOOSER_IFACE: &CStr = c"org.freedesktop.portal.FileChooser";
const REQUEST_IFACE: &CStr = c"org.freedesktop.portal.Request";
const DOC_BUS: &CStr = c"org.freedesktop.portal.Documents";
const DOC_PATH: &CStr = c"/org/freedesktop/portal/documents";
const DOC_IFACE: &CStr = c"org.freedesktop.portal.Documents";

const DOC_FLAG_REUSE_EXISTING: u32 = 1;
const DOC_FLAG_PERSISTENT: u32 = 2;
const DOC_FLAG_AS_NEEDED_BY_APP: u32 = 4;
const DOC_FLAG_DIRECTORY: u32 = 8;

/// Computes XDG-compliant per-app directories (`data`, `caches`, `temp`, `shared`, `assets`)
/// through `exact_linux_api::app_dir`.
pub fn xdg_app_folders(app_id: &str, dev: bool, assets_dir: Option<PathBuf>) -> AppFolders {
    let data_root = exact_linux_api::xdg_root("XDG_DATA_HOME", ".local/share")
        .unwrap_or_else(|_| std::env::temp_dir().join("exact"));
    let cache_root = exact_linux_api::xdg_root("XDG_CACHE_HOME", ".cache")
        .unwrap_or_else(|_| std::env::temp_dir().join("exact"));
    let temp_root = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
        .join("exact");

    let data = exact_linux_api::app_dir(&data_root, app_id, dev);
    let caches = exact_linux_api::app_dir(&cache_root, app_id, dev);
    let temp = exact_linux_api::app_dir(&temp_root, app_id, dev);
    let _ = fs::create_dir_all(&data);
    let _ = fs::create_dir_all(&caches);
    let _ = fs::create_dir_all(&temp);

    AppFolders {
        data,
        caches,
        temp,
        shared: None,
        assets: assets_dir,
    }
}

/// Checks whether `org.freedesktop.portal.Desktop` is reachable on the D-Bus session bus.
pub fn probe_desktop_portal() -> Result<(), String> {
    let api = GioDbusApi::load()?;
    let (conn, close_conn) = connect_bus(api, G_BUS_TYPE_SESSION, None)?;
    let res = dbus_name_available(api, conn, "org.freedesktop.portal.Desktop");
    unsafe {
        if close_conn {
            let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
        }
        (api.g_object_unref)(conn);
    }
    match res {
        Ok(true) => Ok(()),
        Ok(false) => Err(
            "xdg-desktop-portal (org.freedesktop.portal.Desktop) is not running or activatable on \
             the D-Bus session bus"
                .into(),
        ),
        Err(e) => Err(format!("cannot query D-Bus for xdg-desktop-portal: {e}")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PortalBookmark {
    path_bytes: Vec<u8>,
    doc_id: Option<String>,
    writable: bool,
    is_dir: bool,
}

impl PortalBookmark {
    fn from_path(path: &Path, doc_id: Option<String>, writable: bool, is_dir: bool) -> Self {
        Self {
            path_bytes: path.as_os_str().as_bytes().to_vec(),
            doc_id,
            writable,
            is_dir,
        }
    }

    fn path(&self) -> PathBuf {
        PathBuf::from(OsString::from_vec(self.path_bytes.clone()))
    }

    fn to_json(&self) -> JsonValue {
        let mut obj = serde_json::Map::new();
        obj.insert("v".into(), json!(2));
        obj.insert(
            "path_b64".into(),
            json!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&self.path_bytes)),
        );
        if let Some(doc_id) = &self.doc_id {
            obj.insert("doc_id".into(), json!(doc_id));
        }
        obj.insert("writable".into(), json!(self.writable));
        obj.insert("is_dir".into(), json!(self.is_dir));
        JsonValue::Object(obj)
    }

    fn from_json(v: &JsonValue) -> Result<Self, FileError> {
        let ver = v.get("v").and_then(JsonValue::as_u64).unwrap_or(0) as u8;
        let path_bytes = if let Some(b64) = v.get("path_b64").and_then(JsonValue::as_str) {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(b64)
                .map_err(|_| FileError::new("E_INVALID", "invalid portal bookmark path encoding"))?
        } else if ver == 1 {
            v.get("path")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .as_bytes()
                .to_vec()
        } else {
            Vec::new()
        };
        if (ver != 1 && ver != 2) || path_bytes.is_empty() {
            return Err(FileError::new("E_INVALID", "unsupported bookmark version"));
        }
        Ok(Self {
            path_bytes,
            doc_id: v
                .get("doc_id")
                .and_then(JsonValue::as_str)
                .map(str::to_owned),
            writable: v
                .get("writable")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false),
            is_dir: v
                .get("is_dir")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false),
        })
    }

    fn encode(&self) -> Result<String, FileError> {
        let json = serde_json::to_vec(&self.to_json())
            .map_err(|e| FileError::new("E_IO", format!("encode bookmark: {e}")))?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json))
    }

    fn decode(raw: &str) -> Result<Self, FileError> {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(raw)
            .map_err(|_| FileError::new("E_INVALID", "invalid portal document bookmark"))?;
        let val: JsonValue = serde_json::from_slice(&bytes)
            .map_err(|_| FileError::new("E_INVALID", "malformed portal document bookmark"))?;
        Self::from_json(&val)
    }
}

struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

fn format_x11_parent(xid: c_ulong) -> String {
    format!("x11:{xid:x}")
}

fn format_wayland_parent(handle: &str) -> String {
    format!("wayland:{handle}")
}

struct WaylandUnexportGuard {
    slot: DesktopPlatformMainSlot,
    surface: SendPtr,
    handle: String,
    unexport_fn: unsafe extern "C" fn(*mut c_void, *const c_char),
    unref_fn: unsafe extern "C" fn(*mut c_void),
}

impl Drop for WaylandUnexportGuard {
    fn drop(&mut self) {
        let surface = self.surface.0 as usize;
        let handle = self.handle.clone();
        let unexport_fn = self.unexport_fn;
        let unref_fn = self.unref_fn;
        let ran = query_platform_main(&self.slot, move |_| unsafe {
            if let Ok(c) = CString::new(handle) {
                unexport_fn(surface as *mut c_void, c.as_ptr());
            }
            unref_fn(surface as *mut c_void);
        });
        if ran.is_none() {
            // Window closed; surface reference still dropped cleanly.
            unsafe { unref_fn(surface as *mut c_void) };
        }
    }
}

/// Exports the attached GTK4 window's `xdg-desktop-portal` `parent_window` identifier
/// (`x11:<hex>` or `wayland:<handle>`) via `libgtk-4.so.1`, returning an empty string when
/// headless or no window is attached.
fn export_gtk_parent_window(
    slot: &DesktopPlatformMainSlot,
) -> (String, Option<WaylandUnexportGuard>) {
    enum Exported {
        None,
        X11(String),
        Wayland {
            parent: String,
            surface: usize,
            handle: String,
            unexport: usize,
            unref: usize,
        },
    }

    let exported = query_platform_main(slot, |handles| -> Exported {
        let win = handles.linux_gtk_window;
        if win.is_null() {
            return Exported::None;
        }
        let Ok(gtk) = open_so(c"libgtk-4.so.1") else {
            return Exported::None;
        };
        let Ok(gobj) = open_so(c"libgobject-2.0.so.0") else {
            return Exported::None;
        };
        unsafe {
            let Ok(get_surface): Result<unsafe extern "C" fn(*mut c_void) -> *mut c_void, _> =
                load_sym(gtk, c"gtk_native_get_surface")
            else {
                return Exported::None;
            };
            let Ok(is_a): Result<unsafe extern "C" fn(*mut c_void, usize) -> c_int, _> =
                load_sym(gobj, c"g_type_check_instance_is_a")
            else {
                return Exported::None;
            };
            let surface = get_surface(win);
            if surface.is_null() {
                return Exported::None;
            }
            if let (Ok(x11_ty_fn), Ok(x11_xid_fn)) = (
                load_sym::<unsafe extern "C" fn() -> usize>(gtk, c"gdk_x11_surface_get_type"),
                load_sym::<unsafe extern "C" fn(*mut c_void) -> c_ulong>(
                    gtk,
                    c"gdk_x11_surface_get_xid",
                ),
            ) {
                if is_a(surface, x11_ty_fn()) != 0 {
                    let xid = x11_xid_fn(surface);
                    if xid != 0 {
                        return Exported::X11(format_x11_parent(xid));
                    }
                }
            }
            if let (Ok(wl_ty_fn), Ok(wl_export), Ok(wl_unexport), Ok(obj_ref), Ok(obj_unref)) = (
                load_sym::<unsafe extern "C" fn() -> usize>(gtk, c"gdk_wayland_surface_get_type"),
                load_sym::<
                    unsafe extern "C" fn(
                        *mut c_void,
                        unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void),
                        *mut c_void,
                        Option<unsafe extern "C" fn(*mut c_void)>,
                    ) -> c_int,
                >(gtk, c"gdk_wayland_toplevel_export_handle"),
                load_sym::<unsafe extern "C" fn(*mut c_void, *const c_char)>(
                    gtk,
                    c"gdk_wayland_toplevel_unexport_handle",
                ),
                load_sym::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(gobj, c"g_object_ref"),
                load_sym::<unsafe extern "C" fn(*mut c_void)>(gobj, c"g_object_unref"),
            ) {
                if is_a(surface, wl_ty_fn()) != 0 {
                    let api = match GioDbusApi::load() {
                        Ok(a) => a,
                        Err(_) => return Exported::None,
                    };
                    struct WlCb {
                        handle: Option<String>,
                        done: bool,
                    }
                    unsafe extern "C" fn on_wl_handle(
                        _toplevel: *mut c_void,
                        handle: *const c_char,
                        data: *mut c_void,
                    ) {
                        let st = &mut *data.cast::<WlCb>();
                        if !handle.is_null() {
                            if let Ok(s) = CStr::from_ptr(handle).to_str() {
                                if !s.is_empty() {
                                    st.handle = Some(s.to_owned());
                                }
                            }
                        }
                        st.done = true;
                    }
                    let mut st = WlCb {
                        handle: None,
                        done: false,
                    };
                    if wl_export(surface, on_wl_handle, (&raw mut st).cast(), None) != 0 {
                        // Drive pending default GMainContext iterations briefly until Wayland replies.
                        let glib = open_so(c"libglib-2.0.so.0").ok();
                        if let Some(glib) = glib {
                            if let Ok(iter_fn) = load_sym::<
                                unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
                            >(
                                glib, c"g_main_context_iteration"
                            ) {
                                for _ in 0..64 {
                                    if st.done {
                                        break;
                                    }
                                    iter_fn(ptr::null_mut(), 0);
                                    if !st.done {
                                        thread::sleep(std::time::Duration::from_millis(2));
                                    }
                                }
                            }
                        }
                        let _ = api;
                        if let Some(handle) = st.handle {
                            let retained = obj_ref(surface);
                            return Exported::Wayland {
                                parent: format_wayland_parent(&handle),
                                surface: retained as usize,
                                handle,
                                unexport: wl_unexport as usize,
                                unref: obj_unref as usize,
                            };
                        }
                    }
                }
            }
            Exported::None
        }
    });

    match exported {
        Some(Exported::X11(parent)) => (parent, None),
        Some(Exported::Wayland {
            parent,
            surface,
            handle,
            unexport,
            unref,
        }) => {
            let guard = WaylandUnexportGuard {
                slot: slot.clone(),
                surface: SendPtr(surface as *mut c_void),
                handle,
                unexport_fn: unsafe { std::mem::transmute(unexport) },
                unref_fn: unsafe { std::mem::transmute(unref) },
            };
            (parent, Some(guard))
        }
        _ => (String::new(), None),
    }
}

struct PickCancelState {
    cancelled: bool,
    req_path: Option<String>,
    ctx_loop: Option<(GioDbusApi, SendPtr, SendPtr)>,
    close_sent: bool,
}

#[derive(Clone)]
struct ActivePickCancel {
    api: GioDbusApi,
    bus_override: Option<String>,
    state: Arc<Mutex<PickCancelState>>,
    tx: mpsc::Sender<Result<Vec<String>, FileError>>,
}

fn send_portal_close(api: GioDbusApi, bus_override: Option<&str>, path: &str) {
    if let (Ok(c_path), Ok((conn, close_conn))) = (
        CString::new(path),
        connect_bus(api, G_BUS_TYPE_SESSION, bus_override),
    ) {
        unsafe {
            let reply = (api.g_dbus_connection_call_sync)(
                conn,
                PORTAL_BUS.as_ptr(),
                c_path.as_ptr(),
                REQUEST_IFACE.as_ptr(),
                c"Close".as_ptr(),
                ptr::null_mut(),
                ptr::null(),
                G_DBUS_CALL_FLAGS_NONE,
                2_000,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if !reply.is_null() {
                (api.g_variant_unref)(reply);
            }
            if close_conn {
                let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
            }
            (api.g_object_unref)(conn);
        }
    }
}

fn quit_main_loop(api: GioDbusApi, ctx: *mut c_void, lp: *mut c_void) {
    unsafe extern "C" fn quit_cb(data: *mut c_void) -> c_int {
        let (api, lp) = *unsafe { Box::from_raw(data.cast::<(GioDbusApi, *mut c_void)>()) };
        unsafe {
            (api.g_main_loop_quit)(lp);
            (api.g_main_loop_unref)(lp);
        }
        0
    }
    let payload = Box::into_raw(Box::new((api, lp))).cast::<c_void>();
    unsafe {
        (api.g_main_context_invoke_full)(ctx, 0, Some(quit_cb), payload, None);
        (api.g_main_context_unref)(ctx);
    }
}

impl ActivePickCancel {
    fn cancel(&self) {
        let (path_to_close, ctx_loop) = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.cancelled = true;
            let path = if !st.close_sent {
                if let Some(p) = st.req_path.clone() {
                    st.close_sent = true;
                    Some(p)
                } else {
                    None
                }
            } else {
                None
            };
            let cl = st.ctx_loop.as_ref().map(|(api, ctx, lp)| unsafe {
                let c = (api.g_main_context_ref)(ctx.0);
                let l = (api.g_main_loop_ref)(lp.0);
                (*api, c, l)
            });
            (path, cl)
        };
        let _ = self
            .tx
            .send(Err(FileError::new("E_CANCELLED", "file picker cancelled")));
        if let Some(path) = path_to_close {
            send_portal_close(self.api, self.bus_override.as_deref(), &path);
        }
        if let Some((api, ctx, lp)) = ctx_loop {
            quit_main_loop(api, ctx, lp);
        }
    }
}

/// Per-session Linux `xdg-desktop-portal` file/folder picker + persistent document grants (P12).
pub struct LinuxPortalPicker {
    app_id: String,
    bus_override: Option<String>,
    platform_main: DesktopPlatformMainSlot,
    parent_override: Option<String>,
    next_lease: AtomicU64,
    next_token: AtomicU64,
    leases: Mutex<BTreeMap<u64, PathBuf>>,
    active_picks: Mutex<BTreeMap<(u64, u64), ActivePickCancel>>,
    pending_cancels: Mutex<BTreeSet<(u64, u64)>>,
}

impl LinuxPortalPicker {
    pub fn new(app_id: String, _data_dir: PathBuf) -> Self {
        Self::new_with_platform(app_id, Arc::default())
    }

    pub fn new_with_platform(app_id: String, platform_main: DesktopPlatformMainSlot) -> Self {
        let bus_override = std::env::var("EXACT_LINUX_PORTAL_BUS")
            .ok()
            .filter(|s| !s.is_empty());
        Self::new_with_bus_and_platform(app_id, bus_override, platform_main)
    }

    pub fn new_with_bus(app_id: String, _data_dir: PathBuf, bus_override: Option<String>) -> Self {
        Self::new_with_bus_and_platform(app_id, bus_override, Arc::default())
    }

    pub fn new_with_bus_and_platform(
        app_id: String,
        bus_override: Option<String>,
        platform_main: DesktopPlatformMainSlot,
    ) -> Self {
        Self {
            app_id,
            bus_override,
            platform_main,
            parent_override: None,
            next_lease: AtomicU64::new(0),
            next_token: AtomicU64::new(0),
            leases: Mutex::new(BTreeMap::new()),
            active_picks: Mutex::new(BTreeMap::new()),
            pending_cancels: Mutex::new(BTreeSet::new()),
        }
    }

    pub fn with_parent_window_override(mut self, parent: String) -> Self {
        self.parent_override = Some(parent);
        self
    }

    /// Registers `path` with `org.freedesktop.portal.Documents` when available so document grants
    /// survive relaunches under sandboxed portal mounts, returning `(doc_id, resolved_path)`.
    fn register_document_grant(
        &self,
        api: GioDbusApi,
        conn: *mut c_void,
        path: &Path,
        writable: bool,
    ) -> (Option<String>, PathBuf) {
        if let Some(doc_id) = extract_portal_doc_id(path) {
            return (Some(doc_id), path.to_path_buf());
        }
        if !dbus_name_available(api, conn, "org.freedesktop.portal.Documents").unwrap_or(false) {
            return (None, path.to_path_buf());
        }
        let Ok(file) = fs::File::open(path) else {
            return (None, path.to_path_buf());
        };
        let owned_fd: OwnedFd = file.into();
        let Ok(app_c) = CString::new(self.app_id.as_str()) else {
            return (None, path.to_path_buf());
        };
        let flag_bits = document_add_full_flags(path.is_dir());
        let raw_fd = owned_fd.into_raw_fd();
        let doc_id = unsafe {
            let fd_list = (api.g_unix_fd_list_new_from_array)(&raw_fd, 1);
            if fd_list.is_null() {
                drop(OwnedFd::from_raw_fd(raw_fd));
                return (None, path.to_path_buf());
            }
            let h_type = (api.g_variant_type_new)(c"h".as_ptr());
            let h_val = (api.g_variant_new_handle)(0);
            let handles = (api.g_variant_new_array)(h_type, &h_val, 1);
            (api.g_variant_type_free)(h_type);

            let mut perms = vec![(api.g_variant_new_string)(c"read".as_ptr())];
            if writable {
                perms.push((api.g_variant_new_string)(c"write".as_ptr()));
            }
            let s_type = (api.g_variant_type_new)(c"s".as_ptr());
            let perms_arr = (api.g_variant_new_array)(s_type, perms.as_ptr(), perms.len());
            (api.g_variant_type_free)(s_type);

            let flags = (api.g_variant_new_uint32)(flag_bits);
            let app_v = (api.g_variant_new_string)(app_c.as_ptr());
            let parts = [handles, flags, app_v, perms_arr];
            let params = (api.g_variant_new_tuple)(parts.as_ptr(), parts.len());
            let mut err: *mut GError = ptr::null_mut();
            let reply = (api.g_dbus_connection_call_with_unix_fd_list_sync)(
                conn,
                DOC_BUS.as_ptr(),
                DOC_PATH.as_ptr(),
                DOC_IFACE.as_ptr(),
                c"AddFull".as_ptr(),
                params,
                ptr::null(),
                G_DBUS_CALL_FLAGS_NONE,
                2_000,
                fd_list,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut err,
            );
            (api.g_object_unref)(fd_list);
            if reply.is_null() {
                if !err.is_null() {
                    (api.g_error_free)(err);
                }
                None
            } else {
                let ids = (api.g_variant_get_child_value)(reply, 0);
                let found = if (api.g_variant_n_children)(ids) > 0 {
                    let first = (api.g_variant_get_child_value)(ids, 0);
                    let mut len = 0usize;
                    let s_ptr = (api.g_variant_get_string)(first, &mut len);
                    let out = if !s_ptr.is_null() && len > 0 {
                        let bytes = std::slice::from_raw_parts(s_ptr.cast::<u8>(), len);
                        std::str::from_utf8(bytes).ok().map(str::to_owned)
                    } else {
                        None
                    };
                    (api.g_variant_unref)(first);
                    out
                } else {
                    None
                };
                (api.g_variant_unref)(ids);
                (api.g_variant_unref)(reply);
                found
            }
        };
        (doc_id, path.to_path_buf())
    }

    fn verify_portal_doc_grant(&self, doc_id: &str) -> bool {
        let Ok(api) = GioDbusApi::load() else {
            return true;
        };
        let Ok((conn, close_conn)) =
            connect_bus(api, G_BUS_TYPE_SESSION, self.bus_override.as_deref())
        else {
            return true;
        };
        let ok = if dbus_name_available(api, conn, "org.freedesktop.portal.Documents")
            .unwrap_or(false)
        {
            if let Ok(doc_c) = CString::new(doc_id) {
                unsafe {
                    let arg = (api.g_variant_new_string)(doc_c.as_ptr());
                    let params = (api.g_variant_new_tuple)(&arg, 1);
                    let mut err: *mut GError = ptr::null_mut();
                    let reply = (api.g_dbus_connection_call_sync)(
                        conn,
                        DOC_BUS.as_ptr(),
                        DOC_PATH.as_ptr(),
                        DOC_IFACE.as_ptr(),
                        c"Info".as_ptr(),
                        params,
                        ptr::null(),
                        G_DBUS_CALL_FLAGS_NONE,
                        2_000,
                        ptr::null_mut(),
                        &mut err,
                    );
                    if !reply.is_null() {
                        (api.g_variant_unref)(reply);
                        true
                    } else {
                        if !err.is_null() {
                            (api.g_error_free)(err);
                        }
                        false
                    }
                }
            } else {
                false
            }
        } else {
            true
        };
        unsafe {
            if close_conn {
                let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
            }
            (api.g_object_unref)(conn);
        }
        ok
    }
}

fn document_add_full_flags(is_dir: bool) -> u32 {
    let mut flags = DOC_FLAG_REUSE_EXISTING | DOC_FLAG_PERSISTENT | DOC_FLAG_AS_NEEDED_BY_APP;
    if is_dir {
        flags |= DOC_FLAG_DIRECTORY;
    }
    flags
}

fn extract_portal_doc_id(path: &Path) -> Option<String> {
    let mut comps = path.components().peekable();
    while let Some(c) = comps.next() {
        if c.as_os_str() == "doc" {
            if let Some(id) = comps.next() {
                let s = id.as_os_str().to_str()?;
                if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Some(s.to_owned());
                }
            }
        }
    }
    None
}

/// Decodes a `file://` URI into raw Unix path bytes without requiring UTF-8 (B.17).
fn decode_file_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path_part.starts_with('/') {
        return None;
    }
    let bytes = path_part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                decoded.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    if decoded.is_empty() || decoded.contains(&0) {
        return None;
    }
    Some(PathBuf::from(OsString::from_vec(decoded)))
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

struct PortalResponseCtx {
    api: GioDbusApi,
    tx: mpsc::Sender<Result<Vec<String>, FileError>>,
    main_loop: *mut c_void,
}

unsafe extern "C" fn on_portal_response(
    _conn: *mut c_void,
    _sender: *const c_char,
    _path: *const c_char,
    _iface: *const c_char,
    _signal: *const c_char,
    parameters: *mut c_void,
    user_data: *mut c_void,
) {
    if parameters.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*user_data.cast::<PortalResponseCtx>() };
    let api = ctx.api;
    let outcome = unsafe {
        if (api.g_variant_n_children)(parameters) < 2 {
            Err(FileError::new("E_IO", "malformed portal Response signal"))
        } else {
            let status_v = (api.g_variant_get_child_value)(parameters, 0);
            let status = (api.g_variant_get_uint32)(status_v);
            (api.g_variant_unref)(status_v);
            if status == 1 {
                Err(FileError::new("E_CANCELLED", "user cancelled file picker"))
            } else if status != 0 {
                Err(FileError::new(
                    "E_IO",
                    format!("portal file chooser returned status {status}"),
                ))
            } else {
                let results = (api.g_variant_get_child_value)(parameters, 1);
                let uris_v = (api.g_variant_lookup_value)(results, c"uris".as_ptr(), ptr::null());
                let mut uris = Vec::new();
                if !uris_v.is_null() {
                    let count = (api.g_variant_n_children)(uris_v);
                    for i in 0..count {
                        let item = (api.g_variant_get_child_value)(uris_v, i);
                        let mut len = 0usize;
                        let s_ptr = (api.g_variant_get_string)(item, &mut len);
                        if !s_ptr.is_null() {
                            let bytes = std::slice::from_raw_parts(s_ptr.cast::<u8>(), len);
                            if let Ok(s) = std::str::from_utf8(bytes) {
                                uris.push(s.to_owned());
                            }
                        }
                        (api.g_variant_unref)(item);
                    }
                    (api.g_variant_unref)(uris_v);
                }
                (api.g_variant_unref)(results);
                Ok(uris)
            }
        }
    };
    let _ = ctx.tx.send(outcome);
    unsafe { (api.g_main_loop_quit)(ctx.main_loop) };
}

unsafe extern "C" fn destroy_portal_ctx(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<PortalResponseCtx>()) });
    }
}

unsafe fn build_open_file_params(
    api: GioDbusApi,
    parent_window: &str,
    token: &str,
    request: &PickRequest,
) -> Result<*mut c_void, FileError> {
    let parent_c = CString::new(parent_window).unwrap_or_default();
    let token_c =
        CString::new(token).map_err(|_| FileError::new("E_INVALID", "invalid portal token"))?;
    let parent = (api.g_variant_new_string)(parent_c.as_ptr());
    let title = (api.g_variant_new_string)(if request.is_dir {
        c"Choose Folder".as_ptr()
    } else {
        c"Choose File".as_ptr()
    });
    let dict_type = (api.g_variant_type_new)(c"a{sv}".as_ptr());
    let builder = (api.g_variant_builder_new)(dict_type);
    (api.g_variant_type_free)(dict_type);

    let add_entry = |key: &CStr, val: *mut c_void| {
        let k = (api.g_variant_new_string)(key.as_ptr());
        let v = (api.g_variant_new_variant)(val);
        let entry = (api.g_variant_new_dict_entry)(k, v);
        (api.g_variant_builder_add_value)(builder, entry);
    };
    add_entry(
        c"handle_token",
        (api.g_variant_new_string)(token_c.as_ptr()),
    );
    add_entry(
        c"directory",
        (api.g_variant_new_boolean)(c_int::from(request.is_dir)),
    );
    add_entry(
        c"multiple",
        (api.g_variant_new_boolean)(c_int::from(!request.is_dir && request.multiple)),
    );
    add_entry(c"modal", (api.g_variant_new_boolean)(1));

    if !request.is_dir && !request.types.is_empty() {
        let rule_type = (api.g_variant_type_new)(c"(us)".as_ptr());
        let rules_arr_type = (api.g_variant_type_new)(c"a(us)".as_ptr());
        let filter_type = (api.g_variant_type_new)(c"(sa(us))".as_ptr());
        let filters_arr_type = (api.g_variant_type_new)(c"a(sa(us))".as_ptr());
        let rules_builder = (api.g_variant_builder_new)(rules_arr_type);
        let mut added = 0usize;
        for raw in &request.types {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (kind, pat) = if trimmed.contains('/') {
                (1u32, trimmed.to_owned())
            } else {
                let ext = trimmed.trim_start_matches('.').trim_start_matches("*.");
                (0u32, format!("*.{ext}"))
            };
            if let Ok(pat_c) = CString::new(pat) {
                let parts = [
                    (api.g_variant_new_uint32)(kind),
                    (api.g_variant_new_string)(pat_c.as_ptr()),
                ];
                let rule = (api.g_variant_new_tuple)(parts.as_ptr(), 2);
                (api.g_variant_builder_add_value)(rules_builder, rule);
                added += 1;
            }
        }
        if added > 0 {
            let rules_arr = (api.g_variant_builder_end)(rules_builder);
            let f_parts = [
                (api.g_variant_new_string)(c"Allowed Files".as_ptr()),
                rules_arr,
            ];
            let one_filter = (api.g_variant_new_tuple)(f_parts.as_ptr(), 2);
            let filters_builder = (api.g_variant_builder_new)(filters_arr_type);
            (api.g_variant_builder_add_value)(filters_builder, one_filter);
            let filters_arr = (api.g_variant_builder_end)(filters_builder);
            (api.g_variant_builder_unref)(filters_builder);
            add_entry(c"filters", filters_arr);
        }
        (api.g_variant_builder_unref)(rules_builder);
        (api.g_variant_type_free)(rule_type);
        (api.g_variant_type_free)(rules_arr_type);
        (api.g_variant_type_free)(filter_type);
        (api.g_variant_type_free)(filters_arr_type);
    }

    let options = (api.g_variant_builder_end)(builder);
    (api.g_variant_builder_unref)(builder);
    let args = [parent, title, options];
    Ok((api.g_variant_new_tuple)(args.as_ptr(), 3))
}

impl PickedBackend for LinuxPortalPicker {
    fn pick(&self, request: &PickRequest) -> Result<Vec<PickedItem>, FileError> {
        self.pick_for(0, 0, request)
    }

    fn pick_for(
        &self,
        opening: u64,
        request_id: u64,
        request: &PickRequest,
    ) -> Result<Vec<PickedItem>, FileError> {
        let api = GioDbusApi::load().map_err(|e| FileError::new("E_UNAVAILABLE", e))?;
        let seq = self.next_token.fetch_add(1, Ordering::Relaxed) + 1;
        let token = format!("exact_{}_{seq}", std::process::id());
        let (tx, rx) = mpsc::channel::<Result<Vec<String>, FileError>>();
        let cancel_state = Arc::new(Mutex::new(PickCancelState {
            cancelled: false,
            req_path: None,
            ctx_loop: None,
            close_sent: false,
        }));

        if opening != 0 || request_id != 0 {
            if self
                .pending_cancels
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(opening, request_id))
            {
                return Err(FileError::new("E_CANCELLED", "file picker cancelled"));
            }
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    (opening, request_id),
                    ActivePickCancel {
                        api,
                        bus_override: self.bus_override.clone(),
                        state: cancel_state.clone(),
                        tx: tx.clone(),
                    },
                );
        }

        let (parent_window, _wl_guard) = match &self.parent_override {
            Some(p) => (p.clone(), None),
            None => export_gtk_parent_window(&self.platform_main),
        };

        let bus_override = self.bus_override.clone();
        let req_clone = request.clone();
        let tx_worker = tx.clone();
        let state_worker = cancel_state.clone();
        let worker = thread::Builder::new()
            .name("exact-linux-portal-pick".into())
            .spawn(move || unsafe {
                let ctx = (api.g_main_context_new)();
                (api.g_main_context_push_thread_default)(ctx);
                let main_loop = (api.g_main_loop_new)(ctx, 0);
                let cleanup = |conn: *mut c_void, close_conn: bool, sub_id: u32| {
                    {
                        let mut st = state_worker.lock().unwrap_or_else(|e| e.into_inner());
                        st.ctx_loop = None;
                    }
                    if sub_id != 0 && !conn.is_null() {
                        (api.g_dbus_connection_signal_unsubscribe)(conn, sub_id);
                    }
                    if !conn.is_null() {
                        if close_conn {
                            let _ = (api.g_dbus_connection_close_sync)(
                                conn,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            );
                        }
                        (api.g_object_unref)(conn);
                    }
                    (api.g_main_loop_unref)(main_loop);
                    (api.g_main_context_pop_thread_default)(ctx);
                    (api.g_main_context_unref)(ctx);
                };

                if state_worker
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .cancelled
                {
                    let _ = tx_worker.send(Err(FileError::new("E_CANCELLED", "file picker cancelled")));
                    cleanup(ptr::null_mut(), false, 0);
                    return;
                }

                let (conn, close_conn) =
                    match connect_bus(api, G_BUS_TYPE_SESSION, bus_override.as_deref()) {
                        Ok(pair) => pair,
                        Err(e) => {
                            let _ = tx_worker.send(Err(FileError::new(
                                "E_UNAVAILABLE",
                                format!("org.freedesktop.portal.Desktop unavailable: {e}"),
                            )));
                            cleanup(ptr::null_mut(), false, 0);
                            return;
                        }
                    };
                if !dbus_name_available(api, conn, "org.freedesktop.portal.Desktop")
                    .unwrap_or(false)
                {
                    let _ = tx_worker.send(Err(FileError::new(
                        "E_UNAVAILABLE",
                        "xdg-desktop-portal (org.freedesktop.portal.Desktop) is not available on the D-Bus session bus",
                    )));
                    cleanup(conn, close_conn, 0);
                    return;
                }
                let unique_ptr = (api.g_dbus_connection_get_unique_name)(conn);
                let sender = if unique_ptr.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(unique_ptr)
                        .to_string_lossy()
                        .trim_start_matches(':')
                        .replace('.', "_")
                };
                let expected_path =
                    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
                let Ok(path_c) = CString::new(expected_path.as_str()) else {
                    let _ = tx_worker.send(Err(FileError::new("E_INVALID", "invalid request path")));
                    cleanup(conn, close_conn, 0);
                    return;
                };
                let cb_ctx = Box::into_raw(Box::new(PortalResponseCtx {
                    api,
                    tx: tx_worker.clone(),
                    main_loop,
                }))
                .cast::<c_void>();
                let sub_id = (api.g_dbus_connection_signal_subscribe)(
                    conn,
                    PORTAL_BUS.as_ptr(),
                    REQUEST_IFACE.as_ptr(),
                    c"Response".as_ptr(),
                    path_c.as_ptr(),
                    ptr::null(),
                    G_DBUS_SIGNAL_FLAGS_NONE,
                    Some(on_portal_response),
                    cb_ctx,
                    Some(destroy_portal_ctx),
                );
                // Re-check cancellation right before opening the dialog so a pre-OpenFile cancel
                // never leaves an unclosed portal dialog behind (B.15).
                {
                    let mut st = state_worker.lock().unwrap_or_else(|e| e.into_inner());
                    if st.cancelled {
                        drop(st);
                        cleanup(conn, close_conn, sub_id);
                        return;
                    }
                    st.req_path = Some(expected_path.clone());
                }
                let params = match build_open_file_params(api, &parent_window, &token, &req_clone) {
                    Ok(p) => p,
                    Err(e) => {
                        let _ = tx_worker.send(Err(e));
                        cleanup(conn, close_conn, sub_id);
                        return;
                    }
                };
                let mut err: *mut GError = ptr::null_mut();
                let reply = (api.g_dbus_connection_call_sync)(
                    conn,
                    PORTAL_BUS.as_ptr(),
                    PORTAL_PATH.as_ptr(),
                    FILE_CHOOSER_IFACE.as_ptr(),
                    c"OpenFile".as_ptr(),
                    params,
                    ptr::null(),
                    G_DBUS_CALL_FLAGS_NONE,
                    10_000,
                    ptr::null_mut(),
                    &mut err,
                );
                if reply.is_null() {
                    let detail = take_gerror(api, err);
                    let _ = tx_worker.send(Err(FileError::new(
                        "E_UNAVAILABLE",
                        format!("portal FileChooser.OpenFile failed: {detail}"),
                    )));
                    cleanup(conn, close_conn, sub_id);
                    return;
                }
                // Extract the actual request object path returned by OpenFile.
                let returned_path = if (api.g_variant_n_children)(reply) >= 1 {
                    let child = (api.g_variant_get_child_value)(reply, 0);
                    let mut len = 0usize;
                    let s_ptr = (api.g_variant_get_string)(child, &mut len);
                    let s = if !s_ptr.is_null() && len > 0 {
                        std::str::from_utf8(std::slice::from_raw_parts(s_ptr.cast::<u8>(), len))
                            .ok()
                            .map(str::to_owned)
                    } else {
                        None
                    };
                    (api.g_variant_unref)(child);
                    s
                } else {
                    None
                };
                (api.g_variant_unref)(reply);

                let (close_now, should_run) = {
                    let mut st = state_worker.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(actual) = returned_path {
                        st.req_path = Some(actual);
                    }
                    if st.cancelled {
                        let p = if !st.close_sent {
                            st.close_sent = true;
                            st.req_path.clone()
                        } else {
                            None
                        };
                        (p, false)
                    } else {
                        st.ctx_loop = Some((api, SendPtr(ctx), SendPtr(main_loop)));
                        (None, true)
                    }
                };
                if let Some(p) = close_now {
                    send_portal_close(api, bus_override.as_deref(), &p);
                }
                if should_run {
                    (api.g_main_loop_run)(main_loop);
                }
                cleanup(conn, close_conn, sub_id);
            })
            .map_err(|e| FileError::new("E_IO", format!("spawn portal picker thread: {e}")))?;

        // No arbitrary timeout (B.15): wait until the user finishes or cancel_pick/cancel_opening fires.
        let uris_res = rx
            .recv()
            .unwrap_or_else(|_| Err(FileError::new("E_CANCELLED", "file picker closed")));
        if opening != 0 || request_id != 0 {
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(opening, request_id));
        }
        // Always join the worker thread: cancel() quits `GMainLoop`, so it never hangs or leaks.
        let _ = worker.join();
        let uris = uris_res?;
        if uris.is_empty() {
            return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
        }

        let (conn, close_conn) = connect_bus(api, G_BUS_TYPE_SESSION, self.bus_override.as_deref())
            .map_err(|e| FileError::new("E_UNAVAILABLE", e))?;
        let mut items = Vec::with_capacity(uris.len());
        for uri in uris {
            let Some(path) = decode_file_uri(&uri) else {
                continue;
            };
            let (doc_id, resolved_path) =
                self.register_document_grant(api, conn, &path, request.writable);
            let is_dir = resolved_path.is_dir();
            let name = resolved_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bm = PortalBookmark::from_path(&resolved_path, doc_id, request.writable, is_dir);
            let bookmark = bm.encode()?;
            items.push(PickedItem {
                lease_id: 0,
                bookmark,
                name,
                is_dir,
                path: Some(resolved_path),
                fd: None,
            });
        }
        unsafe {
            if close_conn {
                let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
            }
            (api.g_object_unref)(conn);
        }
        if items.is_empty() {
            return Err(FileError::new(
                "E_IO",
                "portal returned no usable file URIs",
            ));
        }
        Ok(items)
    }

    fn cancel_pick(&self, opening: u64, request_id: u64) {
        if opening == 0 && request_id == 0 {
            return;
        }
        let active = self
            .active_picks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(opening, request_id));
        if let Some(active) = active {
            active.cancel();
        } else {
            self.pending_cancels
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert((opening, request_id));
        }
    }

    fn cancel_opening(&self, opening: u64) {
        self.pending_cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(op, _)| *op != opening);
        let doomed: Vec<ActivePickCancel> = {
            let mut map = self.active_picks.lock().unwrap_or_else(|e| e.into_inner());
            let keys: Vec<_> = map
                .keys()
                .copied()
                .filter(|&(op, _)| op == opening)
                .collect();
            keys.into_iter().filter_map(|k| map.remove(&k)).collect()
        };
        for active in doomed {
            active.cancel();
        }
    }

    fn open_picked(&self, bookmark: &str, writable: bool) -> Result<PickedItem, FileError> {
        let bm = PortalBookmark::decode(bookmark)?;
        if writable && !bm.writable {
            return Err(FileError::new(
                "E_DENIED",
                "picked document grant is read-only",
            ));
        }
        if let Some(doc_id) = &bm.doc_id {
            if !self.verify_portal_doc_grant(doc_id) {
                return Err(FileError::new(
                    "E_DENIED",
                    format!("portal document grant `{doc_id}` is no longer valid"),
                ));
            }
        }
        let path = bm.path();
        if !path.exists() {
            return Err(FileError::new(
                "E_NOT_FOUND",
                format!("picked item `{}` no longer exists", path.display()),
            ));
        }
        let lease_id = self.next_lease.fetch_add(1, Ordering::Relaxed) + 1;
        self.leases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(lease_id, path.clone());
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let is_dir = path.is_dir();
        Ok(PickedItem {
            lease_id,
            bookmark: bookmark.to_owned(),
            name,
            is_dir,
            path: Some(path),
            fd: None,
        })
    }

    fn release_picked(&self, lease_id: u64) {
        self.leases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&lease_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b17_non_utf8_uri_and_bookmark_round_trip_losslessly() {
        let uri = "file:///tmp/dir/bad%FF%FEname.txt";
        let path = decode_file_uri(uri).expect("non-UTF-8 file URI must decode");
        assert_eq!(path.as_os_str().as_bytes(), b"/tmp/dir/bad\xFF\xFEname.txt");
        let bm = PortalBookmark::from_path(&path, Some("doc1".into()), true, false);
        let encoded = bm.encode().unwrap();
        let decoded = PortalBookmark::decode(&encoded).unwrap();
        assert_eq!(
            decoded.path().as_os_str().as_bytes(),
            b"/tmp/dir/bad\xFF\xFEname.txt"
        );
        assert_eq!(decoded.doc_id.as_deref(), Some("doc1"));
        assert!(decoded.writable);
    }

    #[test]
    fn b18_folder_add_full_flags_sets_directory_bit() {
        assert_eq!(document_add_full_flags(false) & DOC_FLAG_DIRECTORY, 0);
        assert_eq!(
            document_add_full_flags(true) & DOC_FLAG_DIRECTORY,
            DOC_FLAG_DIRECTORY
        );
    }

    #[test]
    fn b16_parent_window_formatters() {
        assert_eq!(format_x11_parent(0x2a0_0003), "x11:2a00003");
        assert_eq!(format_wayland_parent("abc-123"), "wayland:abc-123");
    }
}
