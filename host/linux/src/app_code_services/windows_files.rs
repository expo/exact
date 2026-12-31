//! Windows Known Folders, COM `IFileOpenDialog` pickers with persistent bookmarks, and
//! `ReadDirectoryChangesW` watching (via `exact_service_files::HostFileService`) for compiled
//! app code (LLP 1279 step 5d, P12).

use base64::Engine;
use exact_service_files::{AppFolders, FileError, PickRequest, PickedBackend, PickedItem};
use serde_json::{json, Value as JsonValue};
use std::{
    collections::BTreeMap,
    ffi::{c_void, OsString},
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct ComDlgFilterSpec {
    name: *const u16,
    spec: *const u16,
}

// `FOLDERID_LocalAppData` = {F1B32785-6FBA-4FCF-9D55-7B8E7F157091}
const FOLDERID_LOCAL_APPDATA: Guid = Guid {
    data1: 0xF1B3_2785,
    data2: 0x6FBA,
    data3: 0x4FCF,
    data4: [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91],
};

// `CLSID_FileOpenDialog` = {DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7}
const CLSID_FILE_OPEN_DIALOG: Guid = Guid {
    data1: 0xDC1C_5A9C,
    data2: 0xE88A,
    data3: 0x4DDE,
    data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
};

// `IID_IFileOpenDialog` = {D57C7288-D4AD-4768-BE02-9D969532D960}
const IID_IFILE_OPEN_DIALOG: Guid = Guid {
    data1: 0xD57C_7288,
    data2: 0xD4AD,
    data3: 0x4768,
    data4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
};

const CLSCTX_INPROC_SERVER: u32 = 0x1;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const FOS_PICKFOLDERS: u32 = 0x0000_0020;
const FOS_FORCEFILESYSTEM: u32 = 0x0000_0040;
const FOS_ALLOWMULTISELECT: u32 = 0x0000_0200;
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
const HRESULT_CANCELLED: i32 = -2147023673i32; // 0x800704C7 (ERROR_CANCELLED)

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        rfid: *const Guid,
        flags: u32,
        token: *mut c_void,
        path_out: *mut *mut u16,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(ptr: *mut c_void);
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        outer: *mut c_void,
        clsctx: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

fn known_local_app_data() -> PathBuf {
    let mut raw: *mut u16 = ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_LOCAL_APPDATA, 0, ptr::null_mut(), &mut raw) };
    if hr >= 0 && !raw.is_null() {
        let path = unsafe {
            let mut len = 0usize;
            while *raw.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(raw, len);
            let p = PathBuf::from(OsString::from_wide(slice));
            CoTaskMemFree(raw.cast());
            p
        };
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
}

/// Resolves Windows per-app known folders (`data`, `caches`, `temp`, `shared`, `assets`).
pub fn windows_app_folders(app_id: &str, dev: bool, assets_dir: Option<PathBuf>) -> AppFolders {
    let space = if dev { "dev" } else { "apps" };
    let root = known_local_app_data()
        .join("Exact")
        .join(space)
        .join(app_id);
    let data = root.join("data");
    let caches = root.join("caches");
    let temp = std::env::temp_dir().join("Exact").join(space).join(app_id);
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

#[derive(Clone, Debug)]
struct WinBookmark {
    v: u8,
    path: String,
    writable: bool,
    is_dir: bool,
}

impl WinBookmark {
    fn to_json(&self) -> JsonValue {
        json!({
            "v": self.v,
            "path": self.path,
            "writable": self.writable,
            "is_dir": self.is_dir,
        })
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
            .map_err(|_| FileError::new("E_INVALID", "invalid Windows picked bookmark"))?;
        let val: JsonValue = serde_json::from_slice(&bytes)
            .map_err(|_| FileError::new("E_INVALID", "malformed Windows picked bookmark"))?;
        Self::from_json(&val)
    }
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let vtbl = *(obj as *const *const usize);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vtbl.add(2));
        release(obj);
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn show_file_open_dialog(request: &PickRequest) -> Result<Vec<PathBuf>, FileError> {
    let init_hr = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED);
    let should_uninit = init_hr >= 0;

    let mut dlg: *mut c_void = ptr::null_mut();
    let hr = CoCreateInstance(
        &CLSID_FILE_OPEN_DIALOG,
        ptr::null_mut(),
        CLSCTX_INPROC_SERVER,
        &IID_IFILE_OPEN_DIALOG,
        &mut dlg,
    );
    if hr < 0 || dlg.is_null() {
        if should_uninit {
            CoUninitialize();
        }
        return Err(FileError::new(
            "E_UNAVAILABLE",
            format!(
                "CoCreateInstance(FileOpenDialog) failed: 0x{:08x}",
                hr as u32
            ),
        ));
    }

    let vtbl = *(dlg as *const *const usize);
    // `IFileDialog` inherits `IModalWindow` (`Show` at 3) and adds:
    // SetFileTypes (4), SetOptions (9), GetOptions (10), SetTitle (17), GetResult (20).
    // `IFileOpenDialog` adds: GetResults (27).
    let show: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(3));
    let set_file_types: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *const ComDlgFilterSpec,
    ) -> i32 = std::mem::transmute(*vtbl.add(4));
    let set_options: unsafe extern "system" fn(*mut c_void, u32) -> i32 =
        std::mem::transmute(*vtbl.add(9));
    let get_options: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        std::mem::transmute(*vtbl.add(10));
    let set_title: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
        std::mem::transmute(*vtbl.add(17));
    let get_results: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(27));

    let mut opts: u32 = 0;
    let _ = get_options(dlg, &mut opts);
    opts |= FOS_FORCEFILESYSTEM;
    if request.is_dir {
        opts |= FOS_PICKFOLDERS;
    } else if request.multiple {
        opts |= FOS_ALLOWMULTISELECT;
    }
    let _ = set_options(dlg, opts);
    let title = to_wide(if request.is_dir {
        "Choose Folder"
    } else {
        "Choose File"
    });
    let _ = set_title(dlg, title.as_ptr());

    let filter_name_w: Vec<u16>;
    let filter_spec_w: Vec<u16>;
    if !request.is_dir && !request.types.is_empty() {
        let mut patterns = Vec::new();
        for raw in &request.types {
            let t = raw.trim();
            if t.is_empty() || t.contains('/') {
                continue;
            }
            let ext = t.trim_start_matches('.').trim_start_matches("*.");
            if !ext.is_empty() {
                patterns.push(format!("*.{ext}"));
            }
        }
        if !patterns.is_empty() {
            filter_name_w = to_wide("Allowed Files");
            filter_spec_w = to_wide(&patterns.join(";"));
            let spec = ComDlgFilterSpec {
                name: filter_name_w.as_ptr(),
                spec: filter_spec_w.as_ptr(),
            };
            let _ = set_file_types(dlg, 1, &spec);
        }
    }

    let hr = show(dlg, ptr::null_mut());
    if hr == HRESULT_CANCELLED {
        com_release(dlg);
        if should_uninit {
            CoUninitialize();
        }
        return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
    }
    if hr < 0 {
        com_release(dlg);
        if should_uninit {
            CoUninitialize();
        }
        return Err(FileError::new(
            "E_IO",
            format!("IFileOpenDialog::Show failed: 0x{:08x}", hr as u32),
        ));
    }

    let mut arr: *mut c_void = ptr::null_mut();
    let hr = get_results(dlg, &mut arr);
    com_release(dlg);
    if hr < 0 || arr.is_null() {
        if should_uninit {
            CoUninitialize();
        }
        return Err(FileError::new(
            "E_IO",
            format!("IFileOpenDialog::GetResults failed: 0x{:08x}", hr as u32),
        ));
    }

    // `IShellItemArray`: GetCount (7), GetItemAt (8).
    let arr_vtbl = *(arr as *const *const usize);
    let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        std::mem::transmute(*arr_vtbl.add(7));
    let get_item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(*arr_vtbl.add(8));
    let mut count: u32 = 0;
    let _ = get_count(arr, &mut count);
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        let mut item: *mut c_void = ptr::null_mut();
        if get_item(arr, i, &mut item) >= 0 && !item.is_null() {
            // `IShellItem::GetDisplayName` is at vtable index 5.
            let item_vtbl = *(item as *const *const usize);
            let get_name: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32 =
                std::mem::transmute(*item_vtbl.add(5));
            let mut raw: *mut u16 = ptr::null_mut();
            if get_name(item, SIGDN_FILESYSPATH, &mut raw) >= 0 && !raw.is_null() {
                let mut len = 0usize;
                while *raw.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(raw, len);
                paths.push(PathBuf::from(OsString::from_wide(slice)));
                CoTaskMemFree(raw.cast());
            }
            com_release(item);
        }
    }
    com_release(arr);
    if should_uninit {
        CoUninitialize();
    }
    Ok(paths)
}

/// Per-session Windows COM `IFileOpenDialog` picker + persistent bookmarks (P12).
pub struct WindowsFilePicker {
    data_dir: PathBuf,
    next_lease: AtomicU64,
    leases: Mutex<BTreeMap<u64, PathBuf>>,
}

impl WindowsFilePicker {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            next_lease: AtomicU64::new(0),
            leases: Mutex::new(BTreeMap::new()),
        }
    }

    fn grants_file(&self) -> PathBuf {
        self.data_dir.join("picked-grants.json")
    }

    fn record_grant(&self, bm: &WinBookmark) {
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

    /// Creates and persists a picked bookmark for `path` without opening a desktop UI dialog
    /// (for headless test verification under LLP 1197.001).
    pub fn make_bookmark_for_path(
        &self,
        path: &Path,
        writable: bool,
        persist: bool,
    ) -> Result<String, FileError> {
        let bm = WinBookmark {
            v: 1,
            path: path.to_string_lossy().into_owned(),
            writable,
            is_dir: path.is_dir(),
        };
        if persist {
            self.record_grant(&bm);
        }
        bm.encode()
    }
}

impl PickedBackend for WindowsFilePicker {
    fn pick(&self, request: &PickRequest) -> Result<Vec<PickedItem>, FileError> {
        let paths = unsafe { show_file_open_dialog(request)? };
        if paths.is_empty() {
            return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
        }
        let mut items = Vec::with_capacity(paths.len());
        for path in paths {
            let is_dir = path.is_dir();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned();
            let bm = WinBookmark {
                v: 1,
                path: path.to_string_lossy().into_owned(),
                writable: request.writable,
                is_dir,
            };
            if request.persist {
                self.record_grant(&bm);
            }
            items.push(PickedItem {
                lease_id: 0,
                bookmark: bm.encode()?,
                name,
                is_dir,
                path: Some(path),
                fd: None,
            });
        }
        Ok(items)
    }

    fn open_picked(&self, bookmark: &str, writable: bool) -> Result<PickedItem, FileError> {
        let bm = WinBookmark::decode(bookmark)?;
        if writable && !bm.writable {
            return Err(FileError::new(
                "E_DENIED",
                "picked document grant is read-only",
            ));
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
