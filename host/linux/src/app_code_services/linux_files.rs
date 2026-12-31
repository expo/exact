//! Linux XDG folders, `xdg-desktop-portal` file/folder pickers with persistent document grants,
//! and `inotify` watching (via `exact_service_files::HostFileService`) for compiled app code
//! (LLP 1279 step 5d, P12).

use super::linux_dbus::{close_if_private, connect_bus, dbus_name_available, load_sym, open_so};
use crate::app_code::{query_platform_main, DesktopPlatformMainSlot};
use base64::Engine;
use exact_service_files::{AppFolders, FileError, PickRequest, PickedBackend, PickedItem};
use gio::glib::{
    self,
    prelude::*,
    variant::{Handle, ObjectPath, Variant},
};
use serde_json::{json, Value as JsonValue};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::{c_char, c_int, c_ulong, c_void, CStr, CString, OsString},
    fs,
    os::fd::OwnedFd,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
};

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER_IFACE: &str = "org.freedesktop.portal.FileChooser";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
const DOC_BUS: &str = "org.freedesktop.portal.Documents";
const DOC_PATH: &str = "/org/freedesktop/portal/documents";
const DOC_IFACE: &str = "org.freedesktop.portal.Documents";

const DOC_FLAG_REUSE_EXISTING: u32 = 1;
const DOC_FLAG_PERSISTENT: u32 = 2;
const DOC_FLAG_AS_NEEDED_BY_APP: u32 = 4;
const DOC_FLAG_DIRECTORY: u32 = 8;

/// Computes XDG-compliant per-app directories through `exact_linux_api::app_dir`.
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
    for dir in [&data, &caches, &temp] {
        let _ = fs::create_dir_all(dir);
    }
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
    let (conn, is_private) = connect_bus(gio::BusType::Session, None, gio::Cancellable::NONE)?;
    let res = dbus_name_available(&conn, PORTAL_BUS);
    close_if_private(&conn, is_private);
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

    fn encode(&self) -> Result<String, FileError> {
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
        let bytes = serde_json::to_vec(&JsonValue::Object(obj))
            .map_err(|e| FileError::new("E_IO", format!("encode bookmark: {e}")))?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
    }

    fn decode(raw: &str) -> Result<Self, FileError> {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(raw)
            .map_err(|_| FileError::new("E_INVALID", "invalid portal document bookmark"))?;
        let v: JsonValue = serde_json::from_slice(&bytes)
            .map_err(|_| FileError::new("E_INVALID", "malformed portal document bookmark"))?;
        let ver = v.get("v").and_then(JsonValue::as_u64).unwrap_or(0);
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
}

fn format_x11_parent(xid: c_ulong) -> String {
    format!("x11:{xid:x}")
}

fn format_wayland_parent(handle: &str) -> String {
    format!("wayland:{handle}")
}

struct WaylandUnexportGuard {
    slot: DesktopPlatformMainSlot,
    surface: usize,
    handle: String,
    unexport: usize,
    unref: usize,
}

impl Drop for WaylandUnexportGuard {
    fn drop(&mut self) {
        let (surface, handle, unexport, unref) =
            (self.surface, self.handle.clone(), self.unexport, self.unref);
        let ran = query_platform_main(&self.slot, move |_| unsafe {
            let unexport_fn: unsafe extern "C" fn(*mut c_void, *const c_char) =
                std::mem::transmute(unexport);
            let unref_fn: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(unref);
            if let Ok(c) = CString::new(handle) {
                unexport_fn(surface as *mut c_void, c.as_ptr());
            }
            unref_fn(surface as *mut c_void);
        });
        if ran.is_none() {
            unsafe {
                let unref_fn: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(unref);
                unref_fn(surface as *mut c_void);
            }
        }
    }
}

/// Exports the attached GTK4 window's `xdg-desktop-portal` `parent_window` identifier
/// (`x11:<hex>` or `wayland:<handle>`) via `libgtk-4.so.1`, returning `""` when headless.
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
        let (Ok(gtk), Ok(gobj)) = (open_so(c"libgtk-4.so.1"), open_so(c"libgobject-2.0.so.0"))
        else {
            return Exported::None;
        };
        unsafe {
            let (Ok(get_surface), Ok(is_a)) = (
                load_sym::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(
                    gtk,
                    c"gtk_native_get_surface",
                ),
                load_sym::<unsafe extern "C" fn(*mut c_void, usize) -> c_int>(
                    gobj,
                    c"g_type_check_instance_is_a",
                ),
            ) else {
                return Exported::None;
            };
            let surface = get_surface(win);
            if surface.is_null() {
                return Exported::None;
            }
            if let (Ok(x11_ty), Ok(x11_xid)) = (
                load_sym::<unsafe extern "C" fn() -> usize>(gtk, c"gdk_x11_surface_get_type"),
                load_sym::<unsafe extern "C" fn(*mut c_void) -> c_ulong>(
                    gtk,
                    c"gdk_x11_surface_get_xid",
                ),
            ) {
                if is_a(surface, x11_ty()) != 0 {
                    let xid = x11_xid(surface);
                    if xid != 0 {
                        return Exported::X11(format_x11_parent(xid));
                    }
                }
            }
            if let (Ok(wl_ty), Ok(wl_export), Ok(wl_unexport), Ok(obj_ref), Ok(obj_unref)) = (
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
                if is_a(surface, wl_ty()) != 0 {
                    struct WlCb {
                        handle: Option<String>,
                        done: bool,
                    }
                    unsafe extern "C" fn on_wl(
                        _: *mut c_void,
                        h: *const c_char,
                        data: *mut c_void,
                    ) {
                        let st = &mut *data.cast::<WlCb>();
                        if !h.is_null() {
                            if let Ok(s) = CStr::from_ptr(h).to_str() {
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
                    if wl_export(surface, on_wl, (&raw mut st).cast(), None) != 0 {
                        let default_ctx = glib::MainContext::default();
                        for _ in 0..64 {
                            if st.done {
                                break;
                            }
                            default_ctx.iteration(false);
                            if !st.done {
                                thread::sleep(std::time::Duration::from_millis(2));
                            }
                        }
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
        }) => (
            parent,
            Some(WaylandUnexportGuard {
                slot: slot.clone(),
                surface,
                handle,
                unexport,
                unref,
            }),
        ),
        _ => (String::new(), None),
    }
}

struct PickCancelState {
    cancelled: bool,
    req_path: Option<String>,
    ctx_loop: Option<(glib::MainContext, glib::MainLoop)>,
    close_sent: bool,
}

#[derive(Clone)]
struct ActivePickCancel {
    bus_override: Option<String>,
    state: Arc<Mutex<PickCancelState>>,
    tx: mpsc::Sender<Result<Vec<String>, FileError>>,
}

fn send_portal_close(bus_override: Option<&str>, path: &str) {
    if let Ok((conn, is_private)) =
        connect_bus(gio::BusType::Session, bus_override, gio::Cancellable::NONE)
    {
        let _ = conn.call_sync(
            Some(PORTAL_BUS),
            path,
            REQUEST_IFACE,
            "Close",
            None,
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            gio::Cancellable::NONE,
        );
        close_if_private(&conn, is_private);
    }
}

impl ActivePickCancel {
    fn cancel(&self) {
        let (path_to_close, ctx_loop) = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.cancelled = true;
            let path = if !st.close_sent {
                st.req_path.clone().inspect(|_| st.close_sent = true)
            } else {
                None
            };
            (path, st.ctx_loop.clone())
        };
        let _ = self
            .tx
            .send(Err(FileError::new("E_CANCELLED", "file picker cancelled")));
        if let Some(path) = path_to_close {
            send_portal_close(self.bus_override.as_deref(), &path);
        }
        if let Some((ctx, main_loop)) = ctx_loop {
            ctx.invoke(move || main_loop.quit());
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

    fn register_document_grant(
        &self,
        conn: &gio::DBusConnection,
        path: &Path,
        writable: bool,
    ) -> (Option<String>, PathBuf) {
        if let Some(doc_id) = extract_portal_doc_id(path) {
            return (Some(doc_id), path.to_path_buf());
        }
        if !dbus_name_available(conn, DOC_BUS).unwrap_or(false) {
            return (None, path.to_path_buf());
        }
        let Ok(file) = fs::File::open(path) else {
            return (None, path.to_path_buf());
        };
        let fd_list = gio::UnixFDList::from_array([OwnedFd::from(file)]);
        let perms: Vec<&str> = if writable {
            vec!["read", "write"]
        } else {
            vec!["read"]
        };
        let params = Variant::tuple_from_iter([
            Variant::array_from_iter::<Handle>([Handle(0).to_variant()]),
            document_add_full_flags(path.is_dir()).to_variant(),
            self.app_id.to_variant(),
            perms.to_variant(),
        ]);
        let doc_id = conn
            .call_with_unix_fd_list_sync(
                Some(DOC_BUS),
                DOC_PATH,
                DOC_IFACE,
                "AddFull",
                Some(&params),
                None,
                gio::DBusCallFlags::NONE,
                2_000,
                Some(&fd_list),
                gio::Cancellable::NONE,
            )
            .ok()
            .and_then(|(reply, _)| reply.child_value(0).get::<Vec<String>>())
            .and_then(|ids| ids.into_iter().next().filter(|s| !s.is_empty()));
        (doc_id, path.to_path_buf())
    }

    fn verify_portal_doc_grant(&self, doc_id: &str) -> bool {
        let Ok((conn, is_private)) = connect_bus(
            gio::BusType::Session,
            self.bus_override.as_deref(),
            gio::Cancellable::NONE,
        ) else {
            return true;
        };
        let ok = if dbus_name_available(&conn, DOC_BUS).unwrap_or(false) {
            conn.call_sync(
                Some(DOC_BUS),
                DOC_PATH,
                DOC_IFACE,
                "Info",
                Some(&(doc_id,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2_000,
                gio::Cancellable::NONE,
            )
            .is_ok()
        } else {
            true
        };
        close_if_private(&conn, is_private);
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
    let mut comps = path.components();
    while let Some(c) = comps.next() {
        if c.as_os_str() == "doc" {
            let s = comps.next()?.as_os_str().to_str()?;
            if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Some(s.to_owned());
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
            let hex = |b: u8| match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            };
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                decoded.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    (!decoded.is_empty() && !decoded.contains(&0))
        .then(|| PathBuf::from(OsString::from_vec(decoded)))
}

fn build_open_file_params(parent_window: &str, token: &str, request: &PickRequest) -> Variant {
    let title = if request.is_dir {
        "Choose Folder"
    } else {
        "Choose File"
    };
    let mut opts = HashMap::<&str, Variant>::new();
    opts.insert("handle_token", token.to_variant());
    opts.insert("directory", request.is_dir.to_variant());
    opts.insert(
        "multiple",
        (!request.is_dir && request.multiple).to_variant(),
    );
    opts.insert("modal", true.to_variant());
    if !request.is_dir && !request.types.is_empty() {
        let rules: Vec<(u32, String)> = request
            .types
            .iter()
            .filter_map(|raw| {
                let t = raw.trim();
                if t.is_empty() {
                    None
                } else if t.contains('/') {
                    Some((1u32, t.to_owned()))
                } else {
                    let ext = t.trim_start_matches('.').trim_start_matches("*.");
                    Some((0u32, format!("*.{ext}")))
                }
            })
            .collect();
        if !rules.is_empty() {
            let filters: Vec<(&str, Vec<(u32, String)>)> = vec![("Allowed Files", rules)];
            opts.insert("filters", filters.to_variant());
        }
    }
    (parent_window, title, opts).to_variant()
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
            .spawn(move || {
                let ctx = glib::MainContext::new();
                let _ = ctx.with_thread_default(|| {
                    let main_loop = glib::MainLoop::new(Some(&ctx), false);
                    if state_worker
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .cancelled
                    {
                        let _ = tx_worker
                            .send(Err(FileError::new("E_CANCELLED", "file picker cancelled")));
                        return;
                    }
                    let (conn, is_private) = match connect_bus(
                        gio::BusType::Session,
                        bus_override.as_deref(),
                        gio::Cancellable::NONE,
                    ) {
                        Ok(pair) => pair,
                        Err(e) => {
                            let _ = tx_worker.send(Err(FileError::new(
                                "E_UNAVAILABLE",
                                format!("org.freedesktop.portal.Desktop unavailable: {e}"),
                            )));
                            return;
                        }
                    };
                    if !dbus_name_available(&conn, PORTAL_BUS).unwrap_or(false) {
                        let _ = tx_worker.send(Err(FileError::new(
                            "E_UNAVAILABLE",
                            "xdg-desktop-portal (org.freedesktop.portal.Desktop) is not available on the D-Bus session bus",
                        )));
                        close_if_private(&conn, is_private);
                        return;
                    }
                    let sender = conn
                        .unique_name()
                        .map(|s| s.as_str().trim_start_matches(':').replace('.', "_"))
                        .unwrap_or_default();
                    let expected_path =
                        format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
                    let tx_sig = tx_worker.clone();
                    let loop_sig = main_loop.clone();
                    let _sub = conn.subscribe_to_signal(
                        Some(PORTAL_BUS),
                        Some(REQUEST_IFACE),
                        Some("Response"),
                        Some(&expected_path),
                        None,
                        gio::DBusSignalFlags::NONE,
                        move |sig| {
                            let outcome = match sig
                                .parameters
                                .get::<(u32, HashMap<String, Variant>)>()
                            {
                                None => Err(FileError::new("E_IO", "malformed portal Response")),
                                Some((1, _)) => {
                                    Err(FileError::new("E_CANCELLED", "user cancelled file picker"))
                                }
                                Some((status, _)) if status != 0 => Err(FileError::new(
                                    "E_IO",
                                    format!("portal file chooser returned status {status}"),
                                )),
                                Some((_, results)) => Ok(results
                                    .get("uris")
                                    .and_then(|v| v.get::<Vec<String>>())
                                    .unwrap_or_default()),
                            };
                            let _ = tx_sig.send(outcome);
                            loop_sig.quit();
                        },
                    );
                    {
                        let mut st = state_worker.lock().unwrap_or_else(|e| e.into_inner());
                        if st.cancelled {
                            drop(st);
                            drop(_sub);
                            close_if_private(&conn, is_private);
                            return;
                        }
                        st.req_path = Some(expected_path);
                    }
                    let params = build_open_file_params(&parent_window, &token, &req_clone);
                    let reply = match conn.call_sync(
                        Some(PORTAL_BUS),
                        PORTAL_PATH,
                        FILE_CHOOSER_IFACE,
                        "OpenFile",
                        Some(&params),
                        None,
                        gio::DBusCallFlags::NONE,
                        10_000,
                        gio::Cancellable::NONE,
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            let _ = tx_worker.send(Err(FileError::new(
                                "E_UNAVAILABLE",
                                format!("portal FileChooser.OpenFile failed: {e}"),
                            )));
                            drop(_sub);
                            close_if_private(&conn, is_private);
                            return;
                        }
                    };
                    let returned_path = reply
                        .get::<(ObjectPath,)>()
                        .map(|(p,)| p.as_str().to_owned());
                    let (close_now, should_run) = {
                        let mut st = state_worker.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(actual) = returned_path {
                            st.req_path = Some(actual);
                        }
                        if st.cancelled {
                            let p = if !st.close_sent {
                                st.req_path.clone().inspect(|_| st.close_sent = true)
                            } else {
                                None
                            };
                            (p, false)
                        } else {
                            st.ctx_loop = Some((ctx.clone(), main_loop.clone()));
                            (None, true)
                        }
                    };
                    if let Some(p) = close_now {
                        send_portal_close(bus_override.as_deref(), &p);
                    }
                    if should_run {
                        main_loop.run();
                    }
                    state_worker
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .ctx_loop = None;
                    drop(_sub);
                    close_if_private(&conn, is_private);
                });
            })
            .map_err(|e| FileError::new("E_IO", format!("spawn portal picker thread: {e}")))?;

        let uris_res = rx
            .recv()
            .unwrap_or_else(|_| Err(FileError::new("E_CANCELLED", "file picker closed")));
        if opening != 0 || request_id != 0 {
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(opening, request_id));
        }
        let _ = worker.join();
        let uris = uris_res?;
        if uris.is_empty() {
            return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
        }

        let (conn, is_private) = connect_bus(
            gio::BusType::Session,
            self.bus_override.as_deref(),
            gio::Cancellable::NONE,
        )
        .map_err(|e| FileError::new("E_UNAVAILABLE", e))?;
        let mut items = Vec::with_capacity(uris.len());
        for uri in uris {
            let Some(path) = decode_file_uri(&uri) else {
                continue;
            };
            let (doc_id, resolved_path) =
                self.register_document_grant(&conn, &path, request.writable);
            let is_dir = resolved_path.is_dir();
            let name = resolved_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bookmark =
                PortalBookmark::from_path(&resolved_path, doc_id, request.writable, is_dir)
                    .encode()?;
            items.push(PickedItem {
                lease_id: 0,
                bookmark,
                name,
                is_dir,
                path: Some(resolved_path),
                fd: None,
            });
        }
        close_if_private(&conn, is_private);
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
        Ok(PickedItem {
            lease_id,
            bookmark: bookmark.to_owned(),
            name,
            is_dir: path.is_dir(),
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
        let decoded = PortalBookmark::decode(&bm.encode().unwrap()).unwrap();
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
