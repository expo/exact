//! Linux XDG folders, `xdg-desktop-portal` file/folder pickers with persistent document grants,
//! and `inotify` watching (via `exact_service_files::HostFileService`) for compiled app code
//! (LLP 1279 step 5d, P12).

use super::linux_dbus::*;
use base64::Engine;
use exact_service_files::{AppFolders, FileError, PickRequest, PickedBackend, PickedItem};
use serde_json::{json, Value as JsonValue};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_int, c_void, CStr, CString},
    fs,
    os::fd::{FromRawFd, IntoRawFd, OwnedFd},
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::Duration,
};

const PORTAL_BUS: &CStr = c"org.freedesktop.portal.Desktop";
const PORTAL_PATH: &CStr = c"/org/freedesktop/portal/desktop";
const FILE_CHOOSER_IFACE: &CStr = c"org.freedesktop.portal.FileChooser";
const REQUEST_IFACE: &CStr = c"org.freedesktop.portal.Request";
const DOC_BUS: &CStr = c"org.freedesktop.portal.Documents";
const DOC_PATH: &CStr = c"/org/freedesktop/portal/documents";
const DOC_IFACE: &CStr = c"org.freedesktop.portal.Documents";

/// Computes XDG-compliant per-app directories (`data`, `caches`, `temp`, `shared`, `assets`).
pub fn xdg_app_folders(app_id: &str, dev: bool, assets_dir: Option<PathBuf>) -> AppFolders {
    let space = if dev { "dev" } else { "apps" };
    let abs_env = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = abs_env("HOME");
    let data_base = abs_env("XDG_DATA_HOME")
        .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")))
        .unwrap_or_else(std::env::temp_dir);
    let cache_base = abs_env("XDG_CACHE_HOME")
        .or_else(|| home.as_ref().map(|h| h.join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    let temp_base = abs_env("XDG_RUNTIME_DIR").unwrap_or_else(std::env::temp_dir);

    let data = data_base.join("exact").join(space).join(app_id);
    let caches = cache_base.join("exact").join(space).join(app_id);
    let temp = temp_base.join("exact").join(space).join(app_id);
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

#[derive(Clone, Debug)]
struct PortalBookmark {
    v: u8,
    path: String,
    doc_id: Option<String>,
    writable: bool,
    is_dir: bool,
}

impl PortalBookmark {
    fn to_json(&self) -> JsonValue {
        let mut obj = serde_json::Map::new();
        obj.insert("v".into(), json!(self.v));
        obj.insert("path".into(), json!(self.path));
        if let Some(doc_id) = &self.doc_id {
            obj.insert("doc_id".into(), json!(doc_id));
        }
        obj.insert("writable".into(), json!(self.writable));
        obj.insert("is_dir".into(), json!(self.is_dir));
        JsonValue::Object(obj)
    }

    fn from_json(v: &JsonValue) -> Result<Self, FileError> {
        let ver = v.get("v").and_then(JsonValue::as_u64).unwrap_or(0) as u8;
        let path = v
            .get("path")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .to_owned();
        if ver != 1 || path.is_empty() {
            return Err(FileError::new("E_INVALID", "unsupported bookmark version"));
        }
        Ok(Self {
            v: ver,
            path,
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

#[derive(Clone)]
struct ActivePickCancel {
    api: GioDbusApi,
    bus_override: Option<String>,
    req_path: Arc<Mutex<Option<String>>>,
    tx: mpsc::Sender<Result<Vec<String>, FileError>>,
}

impl ActivePickCancel {
    fn cancel(&self) {
        let _ = self
            .tx
            .send(Err(FileError::new("E_CANCELLED", "file picker cancelled")));
        if let Some(path) = self
            .req_path
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            if let (Ok(c_path), Ok((conn, close_conn))) = (
                CString::new(path),
                connect_bus(self.api, G_BUS_TYPE_SESSION, self.bus_override.as_deref()),
            ) {
                unsafe {
                    let reply = (self.api.g_dbus_connection_call_sync)(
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
                        (self.api.g_variant_unref)(reply);
                    }
                    if close_conn {
                        let _ = (self.api.g_dbus_connection_close_sync)(
                            conn,
                            ptr::null_mut(),
                            ptr::null_mut(),
                        );
                    }
                    (self.api.g_object_unref)(conn);
                }
            }
        }
    }
}

/// Per-session Linux `xdg-desktop-portal` file/folder picker + persistent document grants (P12).
pub struct LinuxPortalPicker {
    app_id: String,
    data_dir: PathBuf,
    bus_override: Option<String>,
    next_lease: AtomicU64,
    next_token: AtomicU64,
    leases: Mutex<BTreeMap<u64, PathBuf>>,
    active_picks: Mutex<BTreeMap<(u64, u64), ActivePickCancel>>,
}

impl LinuxPortalPicker {
    pub fn new(app_id: String, data_dir: PathBuf) -> Self {
        let bus_override = std::env::var("EXACT_LINUX_PORTAL_BUS")
            .ok()
            .filter(|s| !s.is_empty());
        Self::new_with_bus(app_id, data_dir, bus_override)
    }

    pub fn new_with_bus(app_id: String, data_dir: PathBuf, bus_override: Option<String>) -> Self {
        Self {
            app_id,
            data_dir,
            bus_override,
            next_lease: AtomicU64::new(0),
            next_token: AtomicU64::new(0),
            leases: Mutex::new(BTreeMap::new()),
            active_picks: Mutex::new(BTreeMap::new()),
        }
    }

    fn grants_file(&self) -> PathBuf {
        self.data_dir.join("portal-grants.json")
    }

    fn record_grant(&self, bm: &PortalBookmark) {
        let path = self.grants_file();
        let mut map = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<JsonValue>(&b).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        map.insert(bm.path.clone(), bm.to_json());
        if let Ok(bytes) = serde_json::to_vec_pretty(&JsonValue::Object(map)) {
            let _ = fs::create_dir_all(&self.data_dir);
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, bytes).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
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
        // If the portal already gave us a FUSE path under `$XDG_RUNTIME_DIR/doc/<doc_id>/...`,
        // extract its doc_id directly.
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

            // Flags: REUSE_EXISTING (1) | PERSISTENT (2) | AS_NEEDED_BY_APP (4)
            let flags = (api.g_variant_new_uint32)(1 | 2 | 4);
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
    String::from_utf8(decoded).ok().map(PathBuf::from)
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
    token: &str,
    request: &PickRequest,
) -> Result<*mut c_void, FileError> {
    let token_c =
        CString::new(token).map_err(|_| FileError::new("E_INVALID", "invalid portal token"))?;
    let parent = (api.g_variant_new_string)(c"".as_ptr());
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
        // Build `a(sa(us))` filters for xdg-desktop-portal FileChooser.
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
        let req_path_slot: Arc<Mutex<Option<String>>> = Arc::default();

        if opening != 0 || request_id != 0 {
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    (opening, request_id),
                    ActivePickCancel {
                        api,
                        bus_override: self.bus_override.clone(),
                        req_path: req_path_slot.clone(),
                        tx: tx.clone(),
                    },
                );
        }

        let bus_override = self.bus_override.clone();
        let req_clone = request.clone();
        let tx_worker = tx.clone();
        let req_path_worker = req_path_slot.clone();
        let worker = thread::Builder::new()
            .name("exact-linux-portal-pick".into())
            .spawn(move || unsafe {
                let ctx = (api.g_main_context_new)();
                (api.g_main_context_push_thread_default)(ctx);
                let main_loop = (api.g_main_loop_new)(ctx, 0);
                let conn_res = connect_bus(api, G_BUS_TYPE_SESSION, bus_override.as_deref());
                let (conn, close_conn) = match conn_res {
                    Ok(pair) => pair,
                    Err(e) => {
                        let _ = tx_worker.send(Err(FileError::new(
                            "E_UNAVAILABLE",
                            format!("org.freedesktop.portal.Desktop unavailable: {e}"),
                        )));
                        (api.g_main_loop_unref)(main_loop);
                        (api.g_main_context_pop_thread_default)(ctx);
                        (api.g_main_context_unref)(ctx);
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
                    if close_conn {
                        let _ =
                            (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
                    }
                    (api.g_object_unref)(conn);
                    (api.g_main_loop_unref)(main_loop);
                    (api.g_main_context_pop_thread_default)(ctx);
                    (api.g_main_context_unref)(ctx);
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
                let expected_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
                *req_path_worker.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(expected_path.clone());
                let Ok(path_c) = CString::new(expected_path.as_str()) else {
                    let _ = tx_worker.send(Err(FileError::new("E_INVALID", "invalid request path")));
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
                let params = match build_open_file_params(api, &token, &req_clone) {
                    Ok(p) => p,
                    Err(e) => {
                        let _ = tx_worker.send(Err(e));
                        if sub_id != 0 {
                            (api.g_dbus_connection_signal_unsubscribe)(conn, sub_id);
                        }
                        if close_conn {
                            let _ = (api.g_dbus_connection_close_sync)(
                                conn,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            );
                        }
                        (api.g_object_unref)(conn);
                        (api.g_main_loop_unref)(main_loop);
                        (api.g_main_context_pop_thread_default)(ctx);
                        (api.g_main_context_unref)(ctx);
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
                } else {
                    (api.g_variant_unref)(reply);
                    (api.g_main_loop_run)(main_loop);
                }
                if sub_id != 0 {
                    (api.g_dbus_connection_signal_unsubscribe)(conn, sub_id);
                }
                if close_conn {
                    let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
                }
                (api.g_object_unref)(conn);
                (api.g_main_loop_unref)(main_loop);
                (api.g_main_context_pop_thread_default)(ctx);
                (api.g_main_context_unref)(ctx);
            })
            .map_err(|e| FileError::new("E_IO", format!("spawn portal picker thread: {e}")))?;

        let uris_res = rx
            .recv_timeout(Duration::from_secs(120))
            .unwrap_or_else(|_| Err(FileError::new("E_CANCELLED", "file picker timed out")));
        if opening != 0 || request_id != 0 {
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(opening, request_id));
        }
        // Only join if not cancelled early while the portal dialog is still closing.
        if uris_res.is_ok() {
            let _ = worker.join();
        }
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
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned();
            let bm = PortalBookmark {
                v: 1,
                path: resolved_path.to_string_lossy().into_owned(),
                doc_id,
                writable: request.writable,
                is_dir,
            };
            if request.persist {
                self.record_grant(&bm);
            }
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
        if let Some(active) = self
            .active_picks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(opening, request_id))
        {
            active.cancel();
        }
    }

    fn cancel_opening(&self, opening: u64) {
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
        let path = PathBuf::from(&bm.path);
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
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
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
