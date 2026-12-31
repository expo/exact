//! Windows Known Folders, COM `IFileOpenDialog` pickers with parent `HWND`, cancellation,
//! lossless UTF-16 bookmarks, and `ReadDirectoryChangesW` watching (LLP 1279 step 5d, P12).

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
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct ComDlgFilterSpec {
    name: *const u16,
    spec: *const u16,
}

const FOLDERID_LOCAL_APPDATA: Guid = Guid(
    0xF1B3_2785,
    0x6FBA,
    0x4FCF,
    [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91],
);
const CLSID_FILE_OPEN_DIALOG: Guid = Guid(
    0xDC1C_5A9C,
    0xE88A,
    0x4DDE,
    [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
);
const IID_IFILE_OPEN_DIALOG: Guid = Guid(
    0xD57C_7288,
    0xD4AD,
    0x4768,
    [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
);

const FOS_PICKFOLDERS: u32 = 0x20;
const FOS_FORCEFILESYSTEM: u32 = 0x40;
const FOS_ALLOWMULTISELECT: u32 = 0x200;
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
const HRESULT_CANCELLED: i32 = -2147023673i32;
const WM_CLOSE: u32 = 0x0010;

type EnumWindowsProc = unsafe extern "system" fn(*mut c_void, isize) -> i32;
type TimerProc = unsafe extern "system" fn(*mut c_void, u32, usize, u32);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        rfid: *const Guid,
        flags: u32,
        tok: *mut c_void,
        out: *mut *mut u16,
    ) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(ptr: *mut c_void);
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        clsid: *const Guid,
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
    fn EnumThreadWindows(tid: u32, lpfn: EnumWindowsProc, lparam: isize) -> i32;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> i32;
    fn SetTimer(hwnd: *mut c_void, id: usize, elapse: u32, func: Option<TimerProc>) -> usize;
    fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
}

unsafe fn wide_ptr_to_path(raw: *mut u16) -> PathBuf {
    let mut len = 0usize;
    while *raw.add(len) != 0 {
        len += 1;
    }
    let path = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, len)));
    CoTaskMemFree(raw.cast());
    path
}

pub(super) fn known_local_app_data() -> PathBuf {
    let mut raw = ptr::null_mut();
    if unsafe { SHGetKnownFolderPath(&FOLDERID_LOCAL_APPDATA, 0, ptr::null_mut(), &mut raw) } >= 0
        && !raw.is_null()
    {
        let p = unsafe { wide_ptr_to_path(raw) };
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    std::env::temp_dir()
}

/// Resolves Windows per-app folders through `exact_linux_api::app_dir`.
pub fn windows_app_folders(app_id: &str, dev: bool, assets_dir: Option<PathBuf>) -> AppFolders {
    let data = super::app_data_dir(&super::AppIdentity::new(app_id, dev));
    let caches = data.join("caches");
    let temp = exact_linux_api::app_dir(&std::env::temp_dir().join("Exact"), app_id, dev);
    for d in [&data, &caches, &temp] {
        let _ = fs::create_dir_all(d);
    }
    AppFolders {
        data,
        caches,
        temp,
        shared: None,
        assets: assets_dir,
    }
}

/// Lossless Windows bookmark storing raw UTF-16 code units (survives unpaired surrogates, B.17).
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

    fn encode(&self) -> Result<String, FileError> {
        let json = serde_json::to_vec(&json!({
            "v": 2,
            "path_utf16": self.path_utf16,
            "writable": self.writable,
            "is_dir": self.is_dir,
        }))
        .map_err(|e| FileError::new("E_IO", format!("encode bookmark: {e}")))?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json))
    }

    fn decode(raw: &str) -> Result<Self, FileError> {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(raw)
            .map_err(|_| FileError::new("E_INVALID", "invalid Windows picked bookmark"))?;
        let v: JsonValue = serde_json::from_slice(&bytes)
            .map_err(|_| FileError::new("E_INVALID", "malformed Windows picked bookmark"))?;
        let ver = v.get("v").and_then(JsonValue::as_u64).unwrap_or(0);
        let path_utf16 = if let Some(arr) = v.get("path_utf16").and_then(JsonValue::as_array) {
            arr.iter()
                .map(|i| {
                    i.as_u64()
                        .and_then(|u| u16::try_from(u).ok())
                        .ok_or_else(|| FileError::new("E_INVALID", "invalid UTF-16 code unit"))
                })
                .collect::<Result<Vec<_>, _>>()?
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
}

struct CoGuard(bool);
impl Drop for CoGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

struct ComPtr(*mut c_void);
impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let vtbl = *(self.0 as *const *const usize);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtbl.add(2));
                release(self.0);
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe extern "system" fn close_thread_window_cb(hwnd: *mut c_void, _: isize) -> i32 {
    if !hwnd.is_null() {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    1
}

thread_local! {
    static CURRENT_DIALOG_CANCEL: Cell<*const AtomicBool> = const { Cell::new(ptr::null()) };
}

unsafe extern "system" fn cancel_poll_timer_proc(_: *mut c_void, _: u32, _: usize, _: u32) {
    let flag = CURRENT_DIALOG_CANCEL.with(Cell::get);
    if !flag.is_null() && (*flag).load(Ordering::Acquire) {
        EnumThreadWindows(GetCurrentThreadId(), close_thread_window_cb, 0);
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
    let _co = CoGuard(CoInitializeEx(ptr::null_mut(), 0x2) >= 0);
    let mut raw_dlg = ptr::null_mut();
    let hr = CoCreateInstance(
        &CLSID_FILE_OPEN_DIALOG,
        ptr::null_mut(),
        0x1,
        &IID_IFILE_OPEN_DIALOG,
        &mut raw_dlg,
    );
    if hr < 0 || raw_dlg.is_null() {
        return Err(FileError::new(
            "E_UNAVAILABLE",
            format!(
                "CoCreateInstance(FileOpenDialog) failed: 0x{:08x}",
                hr as u32
            ),
        ));
    }
    let dlg = ComPtr(raw_dlg);
    let vtbl = *(dlg.0 as *const *const usize);
    let show: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(3));
    let set_types: unsafe extern "system" fn(*mut c_void, u32, *const ComDlgFilterSpec) -> i32 =
        std::mem::transmute(*vtbl.add(4));
    let set_opts: unsafe extern "system" fn(*mut c_void, u32) -> i32 =
        std::mem::transmute(*vtbl.add(9));
    let get_opts: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        std::mem::transmute(*vtbl.add(10));
    let set_title: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
        std::mem::transmute(*vtbl.add(17));
    let get_results: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(27));

    let mut opts = 0u32;
    let _ = get_opts(dlg.0, &mut opts);
    opts |= FOS_FORCEFILESYSTEM
        | if request.is_dir {
            FOS_PICKFOLDERS
        } else if request.multiple {
            FOS_ALLOWMULTISELECT
        } else {
            0
        };
    let _ = set_opts(dlg.0, opts);
    let title = to_wide(if request.is_dir {
        "Choose Folder"
    } else {
        "Choose File"
    });
    let _ = set_title(dlg.0, title.as_ptr());

    let (filter_name_w, filter_spec_w);
    if !request.is_dir && !request.types.is_empty() {
        let pats: Vec<String> = request
            .types
            .iter()
            .filter_map(|raw| {
                let t = raw.trim();
                if t.is_empty() || t.contains('/') {
                    return None;
                }
                let ext = t.trim_start_matches('.').trim_start_matches("*.");
                (!ext.is_empty()).then(|| format!("*.{ext}"))
            })
            .collect();
        if !pats.is_empty() {
            filter_name_w = to_wide("Allowed Files");
            filter_spec_w = to_wide(&pats.join(";"));
            let spec = ComDlgFilterSpec {
                name: filter_name_w.as_ptr(),
                spec: filter_spec_w.as_ptr(),
            };
            let _ = set_types(dlg.0, 1, &spec);
        }
    }
    if cancel.load(Ordering::Acquire) {
        return Err(FileError::new("E_CANCELLED", "file picker cancelled"));
    }

    dialog_tid.store(GetCurrentThreadId(), Ordering::Release);
    CURRENT_DIALOG_CANCEL.with(|c| c.set(cancel as *const AtomicBool));
    let timer_id = SetTimer(ptr::null_mut(), 0, 50, Some(cancel_poll_timer_proc));
    let hr = show(dlg.0, parent_hwnd);
    if timer_id != 0 {
        KillTimer(ptr::null_mut(), timer_id);
    }
    CURRENT_DIALOG_CANCEL.with(|c| c.set(ptr::null()));
    dialog_tid.store(0, Ordering::Release);

    if hr == HRESULT_CANCELLED || cancel.load(Ordering::Acquire) {
        return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
    }
    if hr < 0 {
        return Err(FileError::new(
            "E_IO",
            format!("IFileOpenDialog::Show failed: 0x{:08x}", hr as u32),
        ));
    }
    let mut raw_arr = ptr::null_mut();
    let hr = get_results(dlg.0, &mut raw_arr);
    if hr < 0 || raw_arr.is_null() {
        return Err(FileError::new(
            "E_IO",
            format!("IFileOpenDialog::GetResults failed: 0x{:08x}", hr as u32),
        ));
    }
    let arr = ComPtr(raw_arr);
    let arr_vtbl = *(arr.0 as *const *const usize);
    let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        std::mem::transmute(*arr_vtbl.add(7));
    let get_item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(*arr_vtbl.add(8));
    let mut count = 0u32;
    let _ = get_count(arr.0, &mut count);
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        let mut raw_item = ptr::null_mut();
        if get_item(arr.0, i, &mut raw_item) >= 0 && !raw_item.is_null() {
            let item = ComPtr(raw_item);
            let item_vtbl = *(item.0 as *const *const usize);
            let get_name: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32 =
                std::mem::transmute(*item_vtbl.add(5));
            let mut raw = ptr::null_mut();
            if get_name(item.0, SIGDN_FILESYSPATH, &mut raw) >= 0 && !raw.is_null() {
                paths.push(wide_ptr_to_path(raw));
            }
        }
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
        let tid = self.dialog_tid.load(Ordering::Acquire);
        if tid != 0 {
            unsafe { EnumThreadWindows(tid, close_thread_window_cb, 0) };
        }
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
            leases: Mutex::default(),
            active_picks: Mutex::default(),
            pending_cancels: Mutex::default(),
        }
    }

    fn parent_hwnd(&self) -> *mut c_void {
        query_platform_main(&self.platform_main, |h| h.windows_hwnd as usize)
            .filter(|&raw| raw != 0)
            .map_or(ptr::null_mut(), |raw| raw as *mut c_void)
    }

    /// Creates a lossless picked bookmark for `path` without opening a UI dialog (LLP 1197.001).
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
        if (opening, request_id) != (0, 0) {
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
        let res =
            unsafe { show_file_open_dialog(request, self.parent_hwnd(), &cancel, &dialog_tid) };
        if (opening, request_id) != (0, 0) {
            self.active_picks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(opening, request_id));
        }
        let paths = res?;
        if paths.is_empty() {
            return Err(FileError::new("E_CANCELLED", "user cancelled file picker"));
        }
        paths
            .into_iter()
            .map(|path| {
                let is_dir = path.is_dir();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let bookmark = WinBookmark::from_path(&path, request.writable, is_dir).encode()?;
                Ok(PickedItem {
                    lease_id: 0,
                    bookmark,
                    name,
                    is_dir,
                    path: Some(path),
                    fd: None,
                })
            })
            .collect()
    }

    fn cancel_pick(&self, opening: u64, request_id: u64) {
        if (opening, request_id) == (0, 0) {
            return;
        }
        if let Some(active) = self
            .active_picks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(opening, request_id))
        {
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
        let doomed: Vec<_> = {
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
        let mut wide: Vec<u16> = "C:\\temp\\bad_".encode_utf16().collect();
        wide.push(0xD800);
        wide.extend("_file.txt".encode_utf16());
        let path = PathBuf::from(OsString::from_wide(&wide));
        let decoded =
            WinBookmark::decode(&WinBookmark::from_path(&path, true, false).encode().unwrap())
                .unwrap();
        let rt: Vec<u16> = decoded.path().as_os_str().encode_wide().collect();
        assert_eq!(rt, wide);
    }

    #[test]
    fn b16_b18_windows_picker_hwnd_cancel_and_no_grants_file() {
        let tmp = tempfile::tempdir().unwrap();
        let slot: DesktopPlatformMainSlot = Arc::default();
        let sentinel = 0x000B_CAFEusize;
        *slot.lock().unwrap() = Some(Arc::new(move |closure, done| {
            let mut h = exact_library_session::abi::PlatformHandles::empty(
                exact_library_session::abi::platform_kind::WINDOWS,
            );
            h.windows_hwnd = sentinel as *mut c_void;
            closure.run_with(&h);
            done(Ok(()));
        }));
        let picker = WindowsFilePicker::new_with_platform(slot);
        assert_eq!(picker.parent_hwnd() as usize, sentinel);
        picker.cancel_pick(5, 11);
        assert_eq!(
            picker
                .pick_for(5, 11, &PickRequest::default())
                .unwrap_err()
                .code,
            "E_CANCELLED"
        );
        let f = tmp.path().join("doc.txt");
        fs::write(&f, b"hi").unwrap();
        let bm = picker.make_bookmark_for_path(&f, true, true).unwrap();
        assert!(picker.open_picked(&bm, true).is_ok());
        assert!(!tmp.path().join("picked-grants.json").exists());
    }
}
