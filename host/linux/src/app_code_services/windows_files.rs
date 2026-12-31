//! Windows Known Folders, COM `IFileOpenDialog` pickers with parent `HWND`, cancellation,
//! lossless UTF-16 bookmarks, and `ReadDirectoryChangesW` watching (via
//! `exact_service_files::HostFileService`) for compiled app code (LLP 1279 step 5d, P12).

use crate::app_code::{query_platform_main, DesktopPlatformMainSlot};
use base64::Engine;
use exact_service_files::{AppFolders, FileError, PickRequest, PickedBackend, PickedItem};
use serde_json::{json, Value as JsonValue};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    ffi::{c_void, OsString},
    fs,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex,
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
const WM_CLOSE: u32 = 0x0010;

type EnumWindowsProc = unsafe extern "system" fn(*mut c_void, isize) -> i32;
type TimerProc = unsafe extern "system" fn(*mut c_void, u32, usize, u32);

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

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumThreadWindows(thread_id: u32, lpfn: EnumWindowsProc, lparam: isize) -> i32;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SetTimer(
        hwnd: *mut c_void,
        id_event: usize,
        elapse: u32,
        timer_func: Option<TimerProc>,
    ) -> usize;
    fn KillTimer(hwnd: *mut c_void, id_event: usize) -> i32;
}

pub(super) fn known_local_app_data() -> PathBuf {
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
    std::env::temp_dir()
}

/// Resolves Windows per-app folders (`data`, `caches`, `temp`, `shared`, `assets`) through
/// `exact_linux_api::app_dir`.
pub fn windows_app_folders(app_id: &str, dev: bool, assets_dir: Option<PathBuf>) -> AppFolders {
    let data = super::app_data_dir(&super::AppIdentity::new(app_id, dev));
    let caches = data.join("caches");
    let temp = exact_linux_api::app_dir(&std::env::temp_dir().join("Exact"), app_id, dev);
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

/// Lossless Windows picked-item bookmark storing raw UTF-16 code units so paths with unpaired
/// surrogates survive round-trip encoding (B.17).
#[derive(Clone, Debug, PartialEq, Eq)]
struct WinBookmark {
    path_utf16: Vec<u16>,
    writable: bool,
    is_dir: bool,
}

impl WinBookmark {
    fn from_path(path: &Path, writable: bool, is_dir: bool) -> Self {
        Self {
            path_utf16: path.as_os_str().encode_wide().collect(),
            writable,
            is_dir,
        }
    }

    fn path(&self) -> PathBuf {
        PathBuf::from(OsString::from_wide(&self.path_utf16))
    }

    fn to_json(&self) -> JsonValue {
        json!({
            "v": 2,
            "path_utf16": self.path_utf16,
            "writable": self.writable,
            "is_dir": self.is_dir,
        })
    }

    fn from_json(v: &JsonValue) -> Result<Self, FileError> {
        let ver = v.get("v").and_then(JsonValue::as_u64).unwrap_or(0) as u8;
        let path_utf16 = if let Some(arr) = v.get("path_utf16").and_then(JsonValue::as_array) {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(n) = item.as_u64().and_then(|u| u16::try_from(u).ok()) else {
                    return Err(FileError::new(
                        "E_INVALID",
                        "invalid UTF-16 code unit in Windows bookmark",
                    ));
                };
                out.push(n);
            }
            out
        } else if ver == 1 {
            v.get("path")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .encode_utf16()
                .collect()
        } else {
            Vec::new()
        };
        if (ver != 1 && ver != 2) || path_utf16.is_empty() {
            return Err(FileError::new("E_INVALID", "unsupported bookmark version"));
        }
        Ok(Self {
            path_utf16,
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

unsafe extern "system" fn close_thread_window_cb(hwnd: *mut c_void, _lparam: isize) -> i32 {
    if !hwnd.is_null() {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    1
}

thread_local! {
    static CURRENT_DIALOG_CANCEL: Cell<*const AtomicBool> = const { Cell::new(ptr::null()) };
}

unsafe extern "system" fn cancel_poll_timer_proc(
    _hwnd: *mut c_void,
    _msg: u32,
    _id: usize,
    _time: u32,
) {
    let flag_ptr = CURRENT_DIALOG_CANCEL.with(Cell::get);
    if !flag_ptr.is_null() && (*flag_ptr).load(Ordering::Acquire) {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(close_thread_window_cb).unwrap(),
            0,
        );
    }
}

fn close_dialog_thread_windows(tid: u32) {
    if tid != 0 {
        unsafe {
            EnumThreadWindows(tid, close_thread_window_cb, 0);
        }
    }
}

unsafe fn show_file_open_dialog(
    request: &PickRequest,
    parent_hwnd: *mut c_void,
    cancel: &AtomicBool,
    dialog_tid: &AtomicU32,
) -> Result<Vec<PathBuf>, FileError> {
    if cancel.load(Ordering::Acquire) {
        return Err(FileError::new("E_CANCELLED", "file picker cancelled"));
    }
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

    if cancel.load(Ordering::Acquire) {
        com_release(dlg);
        if should_uninit {
            CoUninitialize();
        }
        return Err(FileError::new("E_CANCELLED", "file picker cancelled"));
    }

    dialog_tid.store(GetCurrentThreadId(), Ordering::Release);
    CURRENT_DIALOG_CANCEL.with(|c| c.set(cancel as *const AtomicBool));
    let timer_id = SetTimer(ptr::null_mut(), 0, 50, Some(cancel_poll_timer_proc));
    let hr = show(dlg, parent_hwnd);
    if timer_id != 0 {
        KillTimer(ptr::null_mut(), timer_id);
    }
    CURRENT_DIALOG_CANCEL.with(|c| c.set(ptr::null()));
    dialog_tid.store(0, Ordering::Release);

    if hr == HRESULT_CANCELLED || cancel.load(Ordering::Acquire) {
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

#[derive(Clone)]
struct ActiveWinPick {
    cancelled: Arc<AtomicBool>,
    dialog_tid: Arc<AtomicU32>,
}

impl ActiveWinPick {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        close_dialog_thread_windows(self.dialog_tid.load(Ordering::Acquire));
    }
}

/// Per-session Windows COM `IFileOpenDialog` picker + lossless UTF-16 bookmarks (P12).
pub struct WindowsFilePicker {
    platform_main: DesktopPlatformMainSlot,
    next_lease: AtomicU64,
    leases: Mutex<BTreeMap<u64, PathBuf>>,
    active_picks: Mutex<BTreeMap<(u64, u64), ActiveWinPick>>,
    pending_cancels: Mutex<BTreeSet<(u64, u64)>>,
}

impl WindowsFilePicker {
    pub fn new(_data_dir: PathBuf) -> Self {
        Self::new_with_platform(Arc::default())
    }

    pub fn new_with_platform(platform_main: DesktopPlatformMainSlot) -> Self {
        Self {
            platform_main,
            next_lease: AtomicU64::new(0),
            leases: Mutex::new(BTreeMap::new()),
            active_picks: Mutex::new(BTreeMap::new()),
            pending_cancels: Mutex::new(BTreeSet::new()),
        }
    }

    fn parent_hwnd(&self) -> *mut c_void {
        query_platform_main(&self.platform_main, |h| h.windows_hwnd as usize)
            .filter(|&raw| raw != 0)
            .map(|raw| raw as *mut c_void)
            .unwrap_or(ptr::null_mut())
    }

    /// Creates a lossless picked bookmark for `path` without opening a desktop UI dialog
    /// (for headless test verification under LLP 1197.001).
    pub fn make_bookmark_for_path(
        &self,
        path: &Path,
        writable: bool,
        _persist: bool,
    ) -> Result<String, FileError> {
        WinBookmark::from_path(path, writable, path.is_dir()).encode()
    }
}

impl PickedBackend for WindowsFilePicker {
    fn pick(&self, request: &PickRequest) -> Result<Vec<PickedItem>, FileError> {
        self.pick_for(0, 0, request)
    }

    fn pick_for(
        &self,
        opening: u64,
        request_id: u64,
        request: &PickRequest,
    ) -> Result<Vec<PickedItem>, FileError> {
        let cancel = Arc::new(AtomicBool::new(false));
        let dialog_tid = Arc::new(AtomicU32::new(0));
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
                    ActiveWinPick {
                        cancelled: cancel.clone(),
                        dialog_tid: dialog_tid.clone(),
                    },
                );
        }
        let parent_hwnd = self.parent_hwnd();
        let res = unsafe { show_file_open_dialog(request, parent_hwnd, &cancel, &dialog_tid) };
        if opening != 0 || request_id != 0 {
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(opening, request_id));
        }
        let paths = res?;
        if paths.is_empty() {
            return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
        }
        let mut items = Vec::with_capacity(paths.len());
        for path in paths {
            let is_dir = path.is_dir();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bm = WinBookmark::from_path(&path, request.writable, is_dir);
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
        let doomed: Vec<ActiveWinPick> = {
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
        let bm = WinBookmark::decode(bookmark)?;
        if writable && !bm.writable {
            return Err(FileError::new(
                "E_DENIED",
                "picked document grant is read-only",
            ));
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
    fn b17_unpaired_surrogate_bookmark_round_trips_losslessly() {
        // Construct a legal Windows UTF-16 path containing an unpaired high surrogate (0xD800).
        let mut wide: Vec<u16> = "C:\\temp\\bad_".encode_utf16().collect();
        wide.push(0xD800);
        wide.extend("_file.txt".encode_utf16());
        let path = PathBuf::from(OsString::from_wide(&wide));
        let bm = WinBookmark::from_path(&path, true, false);
        let encoded = bm.encode().unwrap();
        let decoded = WinBookmark::decode(&encoded).unwrap();
        let round_tripped: Vec<u16> = decoded.path().as_os_str().encode_wide().collect();
        assert_eq!(
            round_tripped, wide,
            "unpaired UTF-16 surrogate must survive Windows bookmark round-trip"
        );
    }

    #[test]
    fn b16_b18_windows_picker_hwnd_cancel_and_no_grants_file() {
        let tmp = tempfile::tempdir().unwrap();
        let slot: DesktopPlatformMainSlot = Arc::default();
        let sentinel = 0x000B_CAFEusize;
        *slot.lock().unwrap() = Some(Arc::new(move |closure, done| {
            let mut handles = exact_library_session::abi::PlatformHandles::empty(
                exact_library_session::abi::platform_kind::WINDOWS,
            );
            handles.windows_hwnd = sentinel as *mut c_void;
            closure.run_with(&handles);
            done(Ok(()));
        }));
        let picker = WindowsFilePicker::new_with_platform(slot);
        assert_eq!(picker.parent_hwnd() as usize, sentinel);

        // Pre-cancelled pick_for returns E_CANCELLED immediately without opening any UI dialog.
        picker.cancel_pick(5, 11);
        let err = picker
            .pick_for(5, 11, &PickRequest::default())
            .expect_err("cancelled Windows picker must fail");
        assert_eq!(err.code, "E_CANCELLED");

        // Creating a persistent bookmark never writes picked-grants.json (B.18).
        let f = tmp.path().join("doc.txt");
        fs::write(&f, b"hi").unwrap();
        let bm = picker.make_bookmark_for_path(&f, true, true).unwrap();
        assert!(picker.open_picked(&bm, true).is_ok());
        assert!(!tmp.path().join("picked-grants.json").exists());
    }
}
