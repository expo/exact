//! Windows Credential Manager + DPAPI secrets store, Platform Crypto Provider (TPM 2.0) P-256
//! hardware keys, and Windows Hello presence verification (LLP 1279 step 5d, P12).
//!
//! - Small secrets (`<= 2,560` bytes after policy framing) are stored in Windows Credential
//!   Manager (`CredWriteW` / `CredReadW` / `CredDeleteW`) under `exact:<app_id>:<name>` (or
//!   `exact:dev:<app_id>:<name>` for dev builds).
//! - Larger secrets are encrypted with Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`,
//!   bound to the user account and app+name entropy) and committed via atomic file replacement.
//! - Every secret and TPM key persists its [`UnlockPolicy`]; reads, overwrites, deletes, and key
//!   uses enforce the stricter of the stored policy and the caller's policy.
//! - Windows Hello uses `IUserConsentVerifierInterop::RequestVerificationForWindowAsync` when a
//!   live `HWND` is attached (falling back to `RequestVerificationAsync` when headless), with no
//!   artificial timeout and cancellation wired to `IAsyncInfo::Cancel`.

use super::crypto_util::{
    decode_secret_envelope, decode_tpm_key_file, ecies_decrypt_with_ecdh, encode_secret_envelope,
    encode_tpm_key_file, parse_uncompressed_p256, stricter_unlock_policy, write_file_atomic,
};
use super::tpm2_wire::{
    check_tpm2_response, create_child_p256, ecdh_zgen, extract_p256_public_from_tpm2b,
    flush_context, load_child, sign_sha256, Tpm2Transport, WINDOWS_PCP_SRK_HANDLE,
};
use crate::app_code::{query_platform_main, DesktopPlatformMainSlot};
use exact_service_secrets::native::{
    Accessible, HardwareKeyStore, KeyInfo, KeyOptions, NativeSecretStore, SecretError,
    SecretOptions, UnlockPolicy,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    fs,
    io::ErrorKind,
    path::PathBuf,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const CRED_MAX_BLOB_BYTES: usize = 2560;
const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const CRED_PERSIST_ENTERPRISE: u32 = 3;
const ERROR_NOT_FOUND: u32 = 1168;
const ERROR_NO_SUCH_LOGON_SESSION: u32 = 1312;
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

const MS_PLATFORM_CRYPTO_PROVIDER: &str = "Microsoft Platform Crypto Provider";
const TBS_CONTEXT_VERSION_TWO: u32 = 2;
const TBS_CONTEXT_INCLUDE_TPM20: u32 = 0x4;
const TBS_COMMAND_LOCALITY_ZERO: u32 = 0;
const TBS_COMMAND_PRIORITY_NORMAL: u32 = 200;

#[repr(C)]
struct FileTime {
    low: u32,
    high: u32,
}

#[repr(C)]
struct CredentialW {
    flags: u32,
    kind: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: FileTime,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[repr(C)]
struct TbsContextParams2 {
    version: u32,
    flags: u32,
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredReadW(
        target_name: *const u16,
        kind: u32,
        flags: u32,
        cred: *mut *mut CredentialW,
    ) -> i32;
    fn CredWriteW(cred: *mut CredentialW, flags: u32) -> i32;
    fn CredDeleteW(target_name: *const u16, kind: u32, flags: u32) -> i32;
    fn CredFree(buffer: *mut c_void);
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        data_in: *mut DataBlob,
        description: *const u16,
        optional_entropy: *mut DataBlob,
        reserved: *mut c_void,
        prompt_struct: *mut c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        data_in: *mut DataBlob,
        description_out: *mut *mut u16,
        optional_entropy: *mut DataBlob,
        reserved: *mut c_void,
        prompt_struct: *mut c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn LocalFree(ptr: *mut c_void) -> *mut c_void;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
}

#[link(name = "ncrypt")]
unsafe extern "system" {
    fn NCryptOpenStorageProvider(
        provider: *mut usize,
        provider_name: *const u16,
        flags: u32,
    ) -> i32;
    fn NCryptFreeObject(object: usize) -> i32;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub(super) fn query_windows_hwnd(slot: &DesktopPlatformMainSlot) -> Option<*mut c_void> {
    let raw = query_platform_main(slot, |h| h.windows_hwnd as usize)?;
    (raw != 0).then_some(raw as *mut c_void)
}

/// Checks whether the Windows Platform Crypto Provider (hardware TPM 2.0) is usable.
pub fn probe_windows_tpm() -> Result<(), String> {
    let prov_w = to_wide(MS_PLATFORM_CRYPTO_PROVIDER);
    let mut prov: usize = 0;
    let status = unsafe { NCryptOpenStorageProvider(&mut prov, prov_w.as_ptr(), 0) };
    if status != 0 || prov == 0 {
        return Err(format!(
            "Windows Platform Crypto Provider (TPM) unavailable (NCrypt status=0x{:08x})",
            status as u32
        ));
    }
    unsafe { NCryptFreeObject(prov) };
    Ok(())
}

/// Queries Windows Hello `UserConsentVerifier.CheckAvailabilityAsync()` without showing any UI.
/// Returns the WinRT `UserConsentVerifierAvailability` enum value (`0 = Available`).
pub fn probe_windows_hello() -> Result<u32, String> {
    unsafe { winrt_check_hello_availability() }
}

#[derive(Default)]
struct HelloCancelRegistry {
    active: BTreeMap<(u64, u64), Arc<AtomicBool>>,
    pending: BTreeSet<(u64, u64)>,
}

impl HelloCancelRegistry {
    fn enter(scope: (u64, u64), mutex: &Mutex<Self>) -> Result<Arc<AtomicBool>, SecretError> {
        let flag = Arc::new(AtomicBool::new(false));
        if scope != (0, 0) {
            let mut reg = mutex.lock().unwrap_or_else(|e| e.into_inner());
            if reg.pending.remove(&scope) {
                return Err(SecretError::new(
                    "E_CANCELLED",
                    "Windows Hello verification cancelled",
                ));
            }
            reg.active.insert(scope, flag.clone());
        }
        Ok(flag)
    }

    fn leave(scope: (u64, u64), mutex: &Mutex<Self>) {
        if scope != (0, 0) {
            let mut reg = mutex.lock().unwrap_or_else(|e| e.into_inner());
            reg.active.remove(&scope);
            reg.pending.remove(&scope);
        }
    }

    fn cancel_request(opening: u64, request: u64, mutex: &Mutex<Self>) {
        if (opening, request) == (0, 0) {
            return;
        }
        let mut reg = mutex.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(flag) = reg.active.get(&(opening, request)) {
            flag.store(true, Ordering::Release);
        } else {
            reg.pending.insert((opening, request));
        }
    }

    fn cancel_opening(opening: u64, mutex: &Mutex<Self>) {
        let mut reg = mutex.lock().unwrap_or_else(|e| e.into_inner());
        reg.pending.retain(|(op, _)| *op != opening);
        for ((op, _), flag) in reg.active.iter() {
            if *op == opening {
                flag.store(true, Ordering::Release);
            }
        }
    }
}

type PresenceVerifier = dyn Fn(UnlockPolicy, Option<&str>, Option<*mut c_void>, &AtomicBool) -> Result<(), SecretError>
    + Send
    + Sync;

fn live_windows_hello(
    unlock: UnlockPolicy,
    prompt: Option<&str>,
    hwnd: Option<*mut c_void>,
    cancel: &AtomicBool,
) -> Result<(), SecretError> {
    if unlock == UnlockPolicy::None {
        return Ok(());
    }
    if cancel.load(Ordering::Acquire) {
        return Err(SecretError::new(
            "E_CANCELLED",
            "Windows Hello verification was cancelled",
        ));
    }
    let avail = probe_windows_hello().map_err(|why| SecretError::new("E_PRESENCE", why))?;
    if avail != 0 {
        let detail = match avail {
            1 => "Windows Hello biometric/PIN device is not present",
            2 => "Windows Hello is not configured for the current user",
            3 => "Windows Hello is disabled by system policy",
            4 => "Windows Hello device is busy",
            _ => "Windows Hello is unavailable",
        };
        return Err(SecretError::new("E_PRESENCE", detail));
    }
    let msg = prompt
        .filter(|p| !p.trim().is_empty())
        .unwrap_or("Verify your identity to access this secret");
    let result = unsafe { winrt_request_hello_verification(msg, hwnd, cancel) }
        .map_err(|why| SecretError::new("E_PRESENCE", why))?;
    match result {
        0 => Ok(()), // Verified
        6 => Err(SecretError::new(
            "E_CANCELLED",
            "Windows Hello verification was cancelled",
        )),
        5 => Err(SecretError::new(
            "E_PRESENCE",
            "Windows Hello verification retries exhausted",
        )),
        _ => Err(SecretError::new(
            "E_PRESENCE",
            format!("Windows Hello verification failed (result={result})"),
        )),
    }
}

// WinRT `Windows.Security.Credentials.UI.UserConsentVerifier` FFI over `combase.dll`.
const IID_USER_CONSENT_STATICS: Guid = Guid {
    data1: 0xAF4F_3F91,
    data2: 0x564C,
    data3: 0x4DDC,
    data4: [0xB8, 0xB5, 0x97, 0x34, 0x47, 0x62, 0x7C, 0x65],
};
// `IUserConsentVerifierInterop` = {39E050C3-4E74-441A-8DC0-B81104DF949C}
const IID_USER_CONSENT_INTEROP: Guid = Guid {
    data1: 0x39E0_50C3,
    data2: 0x4E74,
    data3: 0x441A,
    data4: [0x8D, 0xC0, 0xB8, 0x11, 0x04, 0xDF, 0x94, 0x9C],
};
// `IAsyncOperation<UserConsentVerificationResult>` = {FD596FFD-2318-558F-9DBE-D21DF43764A5}
const IID_IASYNC_OP_VERIFICATION_RESULT: Guid = Guid {
    data1: 0xFD59_6FFD,
    data2: 0x2318,
    data3: 0x558F,
    data4: [0x9D, 0xBE, 0xD2, 0x1D, 0xF4, 0x37, 0x64, 0xA5],
};
const IID_IASYNC_INFO: Guid = Guid {
    data1: 0x0000_0036,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

struct WinRtFns {
    ro_init: unsafe extern "system" fn(u32) -> i32,
    ro_uninit: unsafe extern "system" fn(),
    ro_get_factory: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    win_create_str: unsafe extern "system" fn(*const u16, u32, *mut *mut c_void) -> i32,
    win_delete_str: unsafe extern "system" fn(*mut c_void) -> i32,
}

unsafe fn load_winrt() -> Result<WinRtFns, String> {
    let lib = LoadLibraryW(to_wide("combase.dll").as_ptr());
    if lib.is_null() {
        return Err("combase.dll unavailable".into());
    }
    macro_rules! sym {
        ($name:literal, $ty:ty) => {{
            let p = GetProcAddress(lib, $name.as_ptr().cast());
            if p.is_null() {
                return Err(format!("missing {}", $name));
            }
            std::mem::transmute::<*const c_void, $ty>(p)
        }};
    }
    Ok(WinRtFns {
        ro_init: sym!("RoInitialize\0", unsafe extern "system" fn(u32) -> i32),
        ro_uninit: sym!("RoUninitialize\0", unsafe extern "system" fn()),
        ro_get_factory: sym!(
            "RoGetActivationFactory\0",
            unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32
        ),
        win_create_str: sym!(
            "WindowsCreateString\0",
            unsafe extern "system" fn(*const u16, u32, *mut *mut c_void) -> i32
        ),
        win_delete_str: sym!(
            "WindowsDeleteString\0",
            unsafe extern "system" fn(*mut c_void) -> i32
        ),
    })
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let vtbl = *(obj as *const *const usize);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vtbl.add(2));
        release(obj);
    }
}

/// Awaits a WinRT `IAsyncOperation<u32>` with no arbitrary wall-clock timeout; cancelling `cancel`
/// invokes `IAsyncInfo::Cancel()` so the Windows Hello dialog dismisses cleanly.
unsafe fn wait_async_u32(op: *mut c_void, cancel: Option<&AtomicBool>) -> Result<u32, String> {
    let vtbl = *(op as *const *const usize);
    let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(0));
    let mut info: *mut c_void = ptr::null_mut();
    let hr = qi(op, &IID_IASYNC_INFO, &mut info);
    if hr < 0 || info.is_null() {
        return Err(format!(
            "QueryInterface(IAsyncInfo) failed: 0x{:08x}",
            hr as u32
        ));
    }
    let info_vtbl = *(info as *const *const usize);
    let get_status: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        std::mem::transmute(*info_vtbl.add(7));
    let cancel_fn: unsafe extern "system" fn(*mut c_void) -> i32 =
        std::mem::transmute(*info_vtbl.add(9));
    let mut cancel_sent = false;
    let mut status = 0u32;
    loop {
        if !cancel_sent && cancel.is_some_and(|f| f.load(Ordering::Acquire)) {
            cancel_sent = true;
            let _ = cancel_fn(info);
            com_release(info);
            return Ok(6); // Canceled
        }
        let hr = get_status(info, &mut status);
        if hr < 0 {
            com_release(info);
            return Err(format!(
                "IAsyncInfo::get_Status failed: 0x{:08x}",
                hr as u32
            ));
        }
        if status != 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    com_release(info);
    if status == 2 {
        return Ok(6); // Canceled
    }
    if status != 1 {
        return Err(format!(
            "Windows Hello async operation failed (status={status})"
        ));
    }
    let get_results: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        std::mem::transmute(*vtbl.add(8));
    let mut val = 0u32;
    let hr = get_results(op, &mut val);
    if hr < 0 {
        return Err(format!("GetResults failed: 0x{:08x}", hr as u32));
    }
    Ok(val)
}

unsafe fn winrt_check_hello_availability() -> Result<u32, String> {
    let rt = load_winrt()?;
    let init_hr = (rt.ro_init)(1); // RO_INIT_MULTITHREADED
    let should_uninit = init_hr >= 0;
    let class_w: Vec<u16> = "Windows.Security.Credentials.UI.UserConsentVerifier"
        .encode_utf16()
        .collect();
    let mut hstr: *mut c_void = ptr::null_mut();
    let hr = (rt.win_create_str)(class_w.as_ptr(), class_w.len() as u32, &mut hstr);
    if hr < 0 {
        if should_uninit {
            (rt.ro_uninit)();
        }
        return Err(format!("WindowsCreateString failed: 0x{:08x}", hr as u32));
    }
    let mut factory: *mut c_void = ptr::null_mut();
    let hr = (rt.ro_get_factory)(hstr, &IID_USER_CONSENT_STATICS, &mut factory);
    (rt.win_delete_str)(hstr);
    if hr < 0 || factory.is_null() {
        if should_uninit {
            (rt.ro_uninit)();
        }
        return Err(format!(
            "UserConsentVerifier unavailable (hr=0x{:08x})",
            hr as u32
        ));
    }
    let vtbl = *(factory as *const *const usize);
    let check_fn: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(6));
    let mut op: *mut c_void = ptr::null_mut();
    let hr = check_fn(factory, &mut op);
    com_release(factory);
    let res = if hr < 0 || op.is_null() {
        Err(format!(
            "CheckAvailabilityAsync failed: 0x{:08x}",
            hr as u32
        ))
    } else {
        let r = wait_async_u32(op, None);
        com_release(op);
        r
    };
    if should_uninit {
        (rt.ro_uninit)();
    }
    res
}

unsafe fn winrt_request_hello_verification(
    prompt: &str,
    hwnd: Option<*mut c_void>,
    cancel: &AtomicBool,
) -> Result<u32, String> {
    let rt = load_winrt()?;
    let init_hr = (rt.ro_init)(1);
    let should_uninit = init_hr >= 0;
    let class_w: Vec<u16> = "Windows.Security.Credentials.UI.UserConsentVerifier"
        .encode_utf16()
        .collect();
    let mut class_hstr: *mut c_void = ptr::null_mut();
    let hr = (rt.win_create_str)(class_w.as_ptr(), class_w.len() as u32, &mut class_hstr);
    if hr < 0 {
        if should_uninit {
            (rt.ro_uninit)();
        }
        return Err(format!("WindowsCreateString failed: 0x{:08x}", hr as u32));
    }
    let msg_w: Vec<u16> = prompt.encode_utf16().collect();
    let mut msg_hstr: *mut c_void = ptr::null_mut();
    let hr = (rt.win_create_str)(msg_w.as_ptr(), msg_w.len() as u32, &mut msg_hstr);
    if hr < 0 {
        (rt.win_delete_str)(class_hstr);
        if should_uninit {
            (rt.ro_uninit)();
        }
        return Err(format!(
            "WindowsCreateString(prompt) failed: 0x{:08x}",
            hr as u32
        ));
    }

    let mut op: *mut c_void = ptr::null_mut();
    let start_res: Result<(), String> = if let Some(win_hwnd) = hwnd {
        let mut interop: *mut c_void = ptr::null_mut();
        let hr = (rt.ro_get_factory)(class_hstr, &IID_USER_CONSENT_INTEROP, &mut interop);
        if hr >= 0 && !interop.is_null() {
            let vtbl = *(interop as *const *const usize);
            let req_for_win: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *const Guid,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(*vtbl.add(6));
            let call_hr = req_for_win(
                interop,
                win_hwnd,
                msg_hstr,
                &IID_IASYNC_OP_VERIFICATION_RESULT,
                &mut op,
            );
            com_release(interop);
            if call_hr < 0 || op.is_null() {
                Err(format!(
                    "RequestVerificationForWindowAsync failed: 0x{:08x}",
                    call_hr as u32
                ))
            } else {
                Ok(())
            }
        } else {
            Err(format!(
                "IUserConsentVerifierInterop unavailable (hr=0x{:08x})",
                hr as u32
            ))
        }
    } else {
        let mut factory: *mut c_void = ptr::null_mut();
        let hr = (rt.ro_get_factory)(class_hstr, &IID_USER_CONSENT_STATICS, &mut factory);
        if hr < 0 || factory.is_null() {
            Err(format!(
                "UserConsentVerifier unavailable (hr=0x{:08x})",
                hr as u32
            ))
        } else {
            let vtbl = *(factory as *const *const usize);
            let req_fn: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(*vtbl.add(7));
            let call_hr = req_fn(factory, msg_hstr, &mut op);
            com_release(factory);
            if call_hr < 0 || op.is_null() {
                Err(format!(
                    "RequestVerificationAsync failed: 0x{:08x}",
                    call_hr as u32
                ))
            } else {
                Ok(())
            }
        }
    };

    (rt.win_delete_str)(msg_hstr);
    (rt.win_delete_str)(class_hstr);

    let res = match start_res {
        Ok(()) => {
            let r = wait_async_u32(op, Some(cancel));
            com_release(op);
            r
        }
        Err(e) => Err(e),
    };
    if should_uninit {
        (rt.ro_uninit)();
    }
    res
}

/// Per-session Windows Credential Manager (`<= 2560 B`) + DPAPI (`> 2560 B`) secret store (P12).
pub struct WindowsSecretStore {
    app_id: String,
    dev: bool,
    dpapi_dir: PathBuf,
    platform_main: DesktopPlatformMainSlot,
    cancels: Mutex<HelloCancelRegistry>,
    verifier: Arc<PresenceVerifier>,
    lock: Mutex<()>,
}

impl WindowsSecretStore {
    pub fn new(app_id: String, dev: bool, dpapi_dir: PathBuf) -> Self {
        Self::new_with_platform(app_id, dev, dpapi_dir, Arc::default())
    }

    pub fn new_with_platform(
        app_id: String,
        dev: bool,
        dpapi_dir: PathBuf,
        platform_main: DesktopPlatformMainSlot,
    ) -> Self {
        Self {
            app_id,
            dev,
            dpapi_dir,
            platform_main,
            cancels: Mutex::new(HelloCancelRegistry::default()),
            verifier: Arc::new(live_windows_hello),
            lock: Mutex::new(()),
        }
    }

    #[cfg(test)]
    fn with_verifier(mut self, verifier: Arc<PresenceVerifier>) -> Self {
        self.verifier = verifier;
        self
    }

    fn verify_presence(
        &self,
        policy: UnlockPolicy,
        prompt: Option<&str>,
        scope: (u64, u64),
    ) -> Result<(), SecretError> {
        if policy == UnlockPolicy::None {
            return Ok(());
        }
        let flag = HelloCancelRegistry::enter(scope, &self.cancels)?;
        let hwnd = query_windows_hwnd(&self.platform_main);
        let res = (self.verifier)(policy, prompt, hwnd, &flag);
        HelloCancelRegistry::leave(scope, &self.cancels);
        res
    }

    fn target_name(&self, name: &str) -> String {
        if self.dev {
            format!("exact:dev:{}:{name}", self.app_id)
        } else {
            format!("exact:{}:{name}", self.app_id)
        }
    }

    fn dpapi_path(&self, name: &str) -> PathBuf {
        let mut h = Sha256::new();
        h.update(if self.dev { b"dev\0" } else { b"app\0" });
        h.update(self.app_id.as_bytes());
        h.update(b"\0");
        h.update(name.as_bytes());
        let digest = h.finalize();
        let mut hex = String::with_capacity(32);
        for &b in &digest[..16] {
            hex.push_str(&format!("{b:02x}"));
        }
        self.dpapi_dir.join(format!("{hex}.dpapi"))
    }

    fn read_cred(&self, target: &str) -> Result<Option<Vec<u8>>, SecretError> {
        let target_w = to_wide(target);
        let mut cred_ptr: *mut CredentialW = ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_NOT_FOUND || err == ERROR_NO_SUCH_LOGON_SESSION {
                return Ok(None);
            }
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("CredReadW failed (win32 error {err})"),
            ));
        }
        let bytes = unsafe {
            let len = (*cred_ptr).credential_blob_size as usize;
            let data = if len == 0 || (*cred_ptr).credential_blob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts((*cred_ptr).credential_blob, len).to_vec()
            };
            CredFree(cred_ptr.cast());
            data
        };
        Ok(Some(bytes))
    }

    fn write_cred(
        &self,
        target: &str,
        value: &[u8],
        accessible: Accessible,
    ) -> Result<bool, SecretError> {
        let mut target_w = to_wide(target);
        let mut user_w = to_wide(&self.app_id);
        let mut blob_buf = value.to_vec();
        let persist = match accessible {
            Accessible::AfterFirstUnlock | Accessible::WhenUnlocked => CRED_PERSIST_ENTERPRISE,
            _ => CRED_PERSIST_LOCAL_MACHINE,
        };
        let mut cred = CredentialW {
            flags: 0,
            kind: CRED_TYPE_GENERIC,
            target_name: target_w.as_mut_ptr(),
            comment: ptr::null_mut(),
            last_written: FileTime { low: 0, high: 0 },
            credential_blob_size: blob_buf.len() as u32,
            credential_blob: if blob_buf.is_empty() {
                ptr::null_mut()
            } else {
                blob_buf.as_mut_ptr()
            },
            persist,
            attribute_count: 0,
            attributes: ptr::null_mut(),
            target_alias: ptr::null_mut(),
            user_name: user_w.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&mut cred, 0) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_NO_SUCH_LOGON_SESSION {
                return Ok(false);
            }
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("CredWriteW failed (win32 error {err})"),
            ));
        }
        Ok(true)
    }

    fn delete_cred(&self, target: &str) -> Result<(), SecretError> {
        let target_w = to_wide(target);
        let ok = unsafe { CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_NOT_FOUND || err == ERROR_NO_SUCH_LOGON_SESSION {
                return Ok(());
            }
            return Err(SecretError::new(
                "E_IO",
                format!("CredDeleteW failed (win32 error {err})"),
            ));
        }
        Ok(())
    }

    fn remove_dpapi_file(&self, name: &str) -> Result<(), SecretError> {
        match fs::remove_file(self.dpapi_path(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SecretError::new(
                "E_IO",
                format!("remove DPAPI secret `{name}`: {e}"),
            )),
        }
    }

    fn write_dpapi(&self, target: &str, name: &str, value: &[u8]) -> Result<(), SecretError> {
        let mut plain = value.to_vec();
        let mut entropy_bytes = target.as_bytes().to_vec();
        let mut in_blob = DataBlob {
            cb_data: plain.len() as u32,
            pb_data: if plain.is_empty() {
                ptr::null_mut()
            } else {
                plain.as_mut_ptr()
            },
        };
        let mut entropy = DataBlob {
            cb_data: entropy_bytes.len() as u32,
            pb_data: entropy_bytes.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let desc = to_wide(target);
        let ok = unsafe {
            CryptProtectData(
                &mut in_blob,
                desc.as_ptr(),
                &mut entropy,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            let err = unsafe { GetLastError() };
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("CryptProtectData failed (win32 error {err})"),
            ));
        }
        let protected = unsafe {
            let slice =
                std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec();
            LocalFree(out_blob.pb_data.cast());
            slice
        };
        let path = self.dpapi_path(name);
        write_file_atomic(&path, &protected)
            .map_err(|e| SecretError::new("E_IO", format!("commit DPAPI secret `{name}`: {e}")))
    }

    fn read_dpapi(&self, target: &str, name: &str) -> Result<Option<Vec<u8>>, SecretError> {
        let path = self.dpapi_path(name);
        let mut protected = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(SecretError::new(
                    "E_IO",
                    format!("read DPAPI secret `{name}`: {e}"),
                ));
            }
        };
        let mut entropy_bytes = target.as_bytes().to_vec();
        let mut in_blob = DataBlob {
            cb_data: protected.len() as u32,
            pb_data: protected.as_mut_ptr(),
        };
        let mut entropy = DataBlob {
            cb_data: entropy_bytes.len() as u32,
            pb_data: entropy_bytes.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &mut in_blob,
                ptr::null_mut(),
                &mut entropy,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("CryptUnprotectData failed (win32 error {err})"),
            ));
        }
        let plain = unsafe {
            if out_blob.pb_data.is_null() {
                Vec::new()
            } else {
                let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize)
                    .to_vec();
                LocalFree(out_blob.pb_data.cast());
                slice
            }
        };
        Ok(Some(plain))
    }

    fn read_envelope_locked(
        &self,
        target: &str,
        name: &str,
    ) -> Result<Option<(UnlockPolicy, Vec<u8>)>, SecretError> {
        if let Some(raw) = self.read_cred(target)? {
            return decode_secret_envelope(&raw).map(Some);
        }
        if let Some(raw) = self.read_dpapi(target, name)? {
            return decode_secret_envelope(&raw).map(Some);
        }
        Ok(None)
    }
}

impl NativeSecretStore for WindowsSecretStore {
    fn read(&self, name: &str, options: &SecretOptions) -> Result<Option<Vec<u8>>, SecretError> {
        let target = self.target_name(name);
        let found = {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.read_envelope_locked(&target, name)?
        };
        let stored_policy = found
            .as_ref()
            .map(|(p, _)| *p)
            .unwrap_or(UnlockPolicy::None);
        let effective = stricter_unlock_policy(stored_policy, options.unlock);
        self.verify_presence(effective, options.prompt.as_deref(), options.scope)?;
        Ok(found.map(|(_, payload)| payload))
    }

    fn write(&self, name: &str, value: &[u8], options: &SecretOptions) -> Result<(), SecretError> {
        let target = self.target_name(name);
        let existing_policy = {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.read_envelope_locked(&target, name)?
                .map(|(p, _)| p)
                .unwrap_or(UnlockPolicy::None)
        };
        let gate = stricter_unlock_policy(existing_policy, options.unlock);
        self.verify_presence(gate, options.prompt.as_deref(), options.scope)?;

        let enveloped = encode_secret_envelope(options.unlock, value);
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if enveloped.len() <= CRED_MAX_BLOB_BYTES
            && self.write_cred(&target, &enveloped, options.accessible)?
        {
            self.remove_dpapi_file(name)?;
        } else {
            // Delete any stale Credential Manager entry first so a failed delete can never leave
            // an older Credential Manager value shadowing the newly written DPAPI file on read.
            self.delete_cred(&target)?;
            self.write_dpapi(&target, name, &enveloped)?;
        }
        Ok(())
    }

    fn delete(&self, name: &str, options: &SecretOptions) -> Result<(), SecretError> {
        let target = self.target_name(name);
        let existing_policy = {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.read_envelope_locked(&target, name)?
                .map(|(p, _)| p)
                .unwrap_or(UnlockPolicy::None)
        };
        let gate = stricter_unlock_policy(existing_policy, options.unlock);
        self.verify_presence(gate, options.prompt.as_deref(), options.scope)?;

        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let cred_res = self.delete_cred(&target);
        let dpapi_res = self.remove_dpapi_file(name);
        cred_res?;
        dpapi_res
    }

    fn cancel_request(&self, opening: u64, request: u64) {
        HelloCancelRegistry::cancel_request(opening, request, &self.cancels);
    }

    fn cancel_opening(&self, opening: u64) {
        HelloCancelRegistry::cancel_opening(opening, &self.cancels);
    }
}

type TbsCreateFn = unsafe extern "system" fn(*const TbsContextParams2, *mut *mut c_void) -> u32;
type TbsSubmitFn =
    unsafe extern "system" fn(*mut c_void, u32, u32, *const u8, u32, *mut u8, *mut u32) -> u32;
type TbsCloseFn = unsafe extern "system" fn(*mut c_void) -> u32;

struct TbsSession {
    ctx: *mut c_void,
    submit: TbsSubmitFn,
    close: TbsCloseFn,
}

impl TbsSession {
    fn open() -> Result<Self, SecretError> {
        probe_windows_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let dll = to_wide("tbs.dll");
        let module = unsafe { LoadLibraryW(dll.as_ptr()) };
        if module.is_null() {
            return Err(SecretError::new(
                "E_UNSUPPORTED",
                "Windows TPM Base Services (tbs.dll) is unavailable",
            ));
        }
        let create_p = unsafe { GetProcAddress(module, c"Tbsi_Context_Create".as_ptr()) };
        let submit_p = unsafe { GetProcAddress(module, c"Tbsip_Submit_Command".as_ptr()) };
        let close_p = unsafe { GetProcAddress(module, c"Tbsip_Context_Close".as_ptr()) };
        if create_p.is_null() || submit_p.is_null() || close_p.is_null() {
            return Err(SecretError::new(
                "E_UNSUPPORTED",
                "tbs.dll missing required TPM 2.0 entry points",
            ));
        }
        let create: TbsCreateFn = unsafe { std::mem::transmute(create_p) };
        let submit: TbsSubmitFn = unsafe { std::mem::transmute(submit_p) };
        let close: TbsCloseFn = unsafe { std::mem::transmute(close_p) };
        let params = TbsContextParams2 {
            version: TBS_CONTEXT_VERSION_TWO,
            flags: TBS_CONTEXT_INCLUDE_TPM20,
        };
        let mut ctx: *mut c_void = ptr::null_mut();
        let rc = unsafe { create(&params, &mut ctx) };
        if rc != 0 || ctx.is_null() {
            return Err(SecretError::new(
                "E_UNSUPPORTED",
                format!("Tbsi_Context_Create failed (status=0x{rc:08x})"),
            ));
        }
        Ok(Self { ctx, submit, close })
    }
}

impl Tpm2Transport for TbsSession {
    fn transact(&self, cmd: &[u8]) -> Result<Vec<u8>, SecretError> {
        let mut resp = vec![0u8; 4096];
        let mut rlen = resp.len() as u32;
        let rc = unsafe {
            (self.submit)(
                self.ctx,
                TBS_COMMAND_LOCALITY_ZERO,
                TBS_COMMAND_PRIORITY_NORMAL,
                cmd.as_ptr(),
                cmd.len() as u32,
                resp.as_mut_ptr(),
                &mut rlen,
            )
        };
        if rc != 0 {
            return Err(SecretError::new(
                "E_CRYPTO",
                format!("Tbsip_Submit_Command failed (status=0x{rc:08x})"),
            ));
        }
        resp.truncate(rlen as usize);
        check_tpm2_response(&resp)?;
        Ok(resp)
    }
}

impl Drop for TbsSession {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe { (self.close)(self.ctx) };
        }
    }
}

/// Per-session Windows TPM 2.0 hardware-key store (P12).
///
/// Uses Windows' Platform Crypto Provider Storage Root Key (`0x81000001`) via `tbs.dll` so one
/// non-exportable hardware-bound P-256 key supports ECDSA-SHA256 signing, ECDH key agreement, and
/// ECIES decryption inside the TPM silicon, persisting both blobs and unlock policy in one
/// atomically renamed file.
pub struct WindowsTpmKeyStore {
    app_id: String,
    dev: bool,
    key_dir: PathBuf,
    platform_main: DesktopPlatformMainSlot,
    cancels: Mutex<HelloCancelRegistry>,
    verifier: Arc<PresenceVerifier>,
    lock: Mutex<()>,
}

impl WindowsTpmKeyStore {
    pub fn new(app_id: String, dev: bool) -> Self {
        let key_dir =
            super::app_data_dir(&super::AppIdentity::new(app_id.clone(), dev)).join("tpm2");
        Self::new_in_dir(app_id, dev, key_dir)
    }

    pub fn new_in_dir(app_id: String, dev: bool, key_dir: PathBuf) -> Self {
        Self::new_in_dir_with_platform(app_id, dev, key_dir, Arc::default())
    }

    pub fn new_in_dir_with_platform(
        app_id: String,
        dev: bool,
        key_dir: PathBuf,
        platform_main: DesktopPlatformMainSlot,
    ) -> Self {
        Self {
            app_id,
            dev,
            key_dir,
            platform_main,
            cancels: Mutex::new(HelloCancelRegistry::default()),
            verifier: Arc::new(live_windows_hello),
            lock: Mutex::new(()),
        }
    }

    #[cfg(test)]
    fn with_verifier(mut self, verifier: Arc<PresenceVerifier>) -> Self {
        self.verifier = verifier;
        self
    }

    fn verify_presence(
        &self,
        policy: UnlockPolicy,
        prompt: Option<&str>,
        scope: (u64, u64),
    ) -> Result<(), SecretError> {
        if policy == UnlockPolicy::None {
            return Ok(());
        }
        let flag = HelloCancelRegistry::enter(scope, &self.cancels)?;
        let hwnd = query_windows_hwnd(&self.platform_main);
        let res = (self.verifier)(policy, prompt, hwnd, &flag);
        HelloCancelRegistry::leave(scope, &self.cancels);
        res
    }

    fn key_path(&self, name: &str) -> PathBuf {
        let mut h = Sha256::new();
        h.update(if self.dev { b"dev\0" } else { b"app\0" });
        h.update(self.app_id.as_bytes());
        h.update(b"\0");
        h.update(name.as_bytes());
        let digest = h.finalize();
        let mut hex = String::with_capacity(32);
        for &b in &digest[..16] {
            hex.push_str(&format!("{b:02x}"));
        }
        self.key_dir.join(format!("{hex}.tpm2key"))
    }

    fn read_key_file(
        &self,
        name: &str,
    ) -> Result<Option<(UnlockPolicy, Vec<u8>, Vec<u8>)>, SecretError> {
        let path = self.key_path(name);
        match fs::read(&path) {
            Ok(bytes) => decode_tpm_key_file(&bytes).map(Some),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(SecretError::new(
                "E_IO",
                format!("read TPM key `{name}`: {e}"),
            )),
        }
    }

    fn with_loaded_key<T>(
        &self,
        name: &str,
        options: &KeyOptions,
        f: impl FnOnce(&TbsSession, u32) -> Result<T, SecretError>,
    ) -> Result<T, SecretError> {
        let (stored_policy, priv_blob, pub_blob) = {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.read_key_file(name)?
                .ok_or_else(|| SecretError::new("E_NOT_FOUND", format!("key `{name}` not found")))?
        };
        let effective = stricter_unlock_policy(stored_policy, options.unlock);
        self.verify_presence(effective, options.prompt.as_deref(), options.scope)?;

        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let tbs = TbsSession::open()?;
        let key_handle = load_child(&tbs, WINDOWS_PCP_SRK_HANDLE, &priv_blob, &pub_blob)?;
        let res = f(&tbs, key_handle);
        flush_context(&tbs, key_handle);
        res
    }
}

impl HardwareKeyStore for WindowsTpmKeyStore {
    fn make(&self, name: &str, options: &KeyOptions) -> Result<KeyInfo, SecretError> {
        let existing_policy = {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.read_key_file(name)?
                .map(|(p, _, _)| p)
                .unwrap_or(UnlockPolicy::None)
        };
        let gate = stricter_unlock_policy(existing_policy, options.unlock);
        self.verify_presence(gate, options.prompt.as_deref(), options.scope)?;

        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let tbs = TbsSession::open()?;
        let (priv_blob, pub_blob) = create_child_p256(&tbs, WINDOWS_PCP_SRK_HANDLE)?;
        let public_key = extract_p256_public_from_tpm2b(&pub_blob)?;
        let path = self.key_path(name);
        let encoded = encode_tpm_key_file(options.unlock, &priv_blob, &pub_blob);
        write_file_atomic(&path, &encoded)
            .map_err(|e| SecretError::new("E_IO", format!("cannot save TPM wrapped key: {e}")))?;
        Ok(KeyInfo {
            public_key,
            hardware_backed: true,
            strong_box: true,
        })
    }

    fn public_key(
        &self,
        name: &str,
        _options: &KeyOptions,
    ) -> Result<Option<KeyInfo>, SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        probe_windows_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let Some((_, _, pub_blob)) = self.read_key_file(name)? else {
            return Ok(None);
        };
        let public_key = extract_p256_public_from_tpm2b(&pub_blob)?;
        Ok(Some(KeyInfo {
            public_key,
            hardware_backed: true,
            strong_box: true,
        }))
    }

    fn sign(&self, name: &str, data: &[u8], options: &KeyOptions) -> Result<Vec<u8>, SecretError> {
        let digest: [u8; 32] = Sha256::digest(data).into();
        self.with_loaded_key(name, options, |tbs, key| sign_sha256(tbs, key, &digest))
    }

    fn decrypt(
        &self,
        name: &str,
        ciphertext: &[u8],
        options: &KeyOptions,
    ) -> Result<Vec<u8>, SecretError> {
        ecies_decrypt_with_ecdh(ciphertext, |eph_pub| self.agree(name, eph_pub, options))
    }

    fn agree(
        &self,
        name: &str,
        peer_public_key: &[u8],
        options: &KeyOptions,
    ) -> Result<Vec<u8>, SecretError> {
        let (x, y) = parse_uncompressed_p256(peer_public_key)?;
        self.with_loaded_key(name, options, |tbs, key| ecdh_zgen(tbs, key, x, y))
    }

    fn delete(&self, name: &str, options: &KeyOptions) -> Result<(), SecretError> {
        let existing_policy = {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            self.read_key_file(name)?
                .map(|(p, _, _)| p)
                .unwrap_or(UnlockPolicy::None)
        };
        let gate = stricter_unlock_policy(existing_policy, options.unlock);
        self.verify_presence(gate, options.prompt.as_deref(), options.scope)?;

        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        probe_windows_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let path = self.key_path(name);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SecretError::new(
                "E_IO",
                format!("cannot delete TPM key `{name}`: {e}"),
            )),
        }
    }

    fn cancel_request(&self, opening: u64, request: u64) {
        HelloCancelRegistry::cancel_request(opening, request, &self.cancels);
    }

    fn cancel_opening(&self, opening: u64) {
        HelloCancelRegistry::cancel_opening(opening, &self.cancels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn windows_secret_and_tpm_stores_separate_dev_and_prod() {
        let prod_s =
            WindowsSecretStore::new("com.example.win".into(), false, PathBuf::from("C:\\tmp\\p"));
        let dev_s =
            WindowsSecretStore::new("com.example.win".into(), true, PathBuf::from("C:\\tmp\\d"));
        assert_ne!(prod_s.target_name("tok"), dev_s.target_name("tok"));
        assert_ne!(prod_s.dpapi_path("tok"), dev_s.dpapi_path("tok"));

        let prod_k = WindowsTpmKeyStore::new("com.example.win".into(), false);
        let dev_k = WindowsTpmKeyStore::new("com.example.win".into(), true);
        assert_ne!(prod_k.key_dir, dev_k.key_dir);
        assert_ne!(prod_k.key_path("sig"), dev_k.key_path("sig"));
    }

    #[test]
    fn b13_windows_dpapi_errors_propagate_and_large_write_replaces_small_cred() {
        let tmp = tempfile::tempdir().unwrap();
        let store = WindowsSecretStore::new(
            format!("com.example.b13.{}", std::process::id()),
            true,
            tmp.path().to_path_buf(),
        );
        // 1. Directory in place of DPAPI file must report E_IO (never Ok(None) or Ok(())).
        let bad_path = store.dpapi_path("blocked");
        fs::create_dir_all(&bad_path).unwrap();
        let r_err = store
            .read("blocked", &SecretOptions::default())
            .expect_err("read_dpapi on non-NotFound error must not report absent");
        assert_eq!(r_err.code, "E_IO");
        let d_err = store
            .delete("blocked", &SecretOptions::default())
            .expect_err("delete on non-NotFound DPAPI remove error must fail");
        assert_eq!(d_err.code, "E_IO");
        fs::remove_dir(&bad_path).unwrap();

        // 2. Small CredMan secret overwritten by >2560 B DPAPI secret removes old CredMan entry.
        store
            .write("swap", b"small-old", &SecretOptions::default())
            .unwrap();
        let big = vec![b'B'; 4096];
        store
            .write("swap", &big, &SecretOptions::default())
            .unwrap();
        assert_eq!(
            store.read("swap", &SecretOptions::default()).unwrap(),
            Some(big)
        );
        store.delete("swap", &SecretOptions::default()).unwrap();
        assert_eq!(store.read("swap", &SecretOptions::default()).unwrap(), None);
    }

    #[test]
    fn b14_stored_unlock_policy_and_window_hwnd_are_enforced_without_caller_unlock() {
        let tmp = tempfile::tempdir().unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let last_policy = Arc::new(Mutex::new(UnlockPolicy::None));
        let last_hwnd = Arc::new(Mutex::new(0usize));
        let allow = Arc::new(AtomicBool::new(true));

        let calls_v = calls.clone();
        let pol_v = last_policy.clone();
        let hwnd_v = last_hwnd.clone();
        let allow_v = allow.clone();
        let verifier: Arc<PresenceVerifier> = Arc::new(move |pol, _prompt, hwnd, _cancel| {
            calls_v.fetch_add(1, Ordering::SeqCst);
            *pol_v.lock().unwrap() = pol;
            *hwnd_v.lock().unwrap() = hwnd.map(|p| p as usize).unwrap_or(0);
            if allow_v.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err(SecretError::new("E_PRESENCE", "denied in test"))
            }
        });

        let slot: DesktopPlatformMainSlot = Arc::default();
        let sentinel_hwnd = 0x1234_5678usize;
        *slot.lock().unwrap() = Some(Arc::new(move |closure, done| {
            let mut handles = exact_library_session::abi::PlatformHandles::empty(
                exact_library_session::abi::platform_kind::WINDOWS,
            );
            handles.windows_hwnd = sentinel_hwnd as *mut c_void;
            closure.run_with(&handles);
            done(Ok(()));
        }));

        let store = WindowsSecretStore::new_with_platform(
            format!("com.example.b14.{}", std::process::id()),
            true,
            tmp.path().to_path_buf(),
            slot.clone(),
        )
        .with_verifier(verifier.clone());

        // Write a secret protected with UserPresence.
        let protect = SecretOptions {
            unlock: UnlockPolicy::UserPresence,
            ..SecretOptions::default()
        };
        store.write("guarded", b"top-secret", &protect).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(*last_hwnd.lock().unwrap(), sentinel_hwnd);

        // Read WITHOUT passing unlock policy: stored UserPresence MUST still be enforced!
        let got = store.read("guarded", &SecretOptions::default()).unwrap();
        assert_eq!(got.as_deref(), Some(&b"top-secret"[..]));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(*last_policy.lock().unwrap(), UnlockPolicy::UserPresence);

        // When presence is denied, read/overwrite/delete omitting unlock MUST all fail!
        allow.store(false, Ordering::SeqCst);
        assert_eq!(
            store
                .read("guarded", &SecretOptions::default())
                .unwrap_err()
                .code,
            "E_PRESENCE"
        );
        assert_eq!(
            store
                .write("guarded", b"overwrite", &SecretOptions::default())
                .unwrap_err()
                .code,
            "E_PRESENCE"
        );
        assert_eq!(
            store
                .delete("guarded", &SecretOptions::default())
                .unwrap_err()
                .code,
            "E_PRESENCE"
        );

        // Re-allow to clean up CredMan entry.
        allow.store(true, Ordering::SeqCst);
        store.delete("guarded", &SecretOptions::default()).unwrap();

        // Single atomic TPM key file carries stored unlock policy and enforces it on sign/delete.
        let key_store = WindowsTpmKeyStore::new_in_dir_with_platform(
            format!("com.example.b14k.{}", std::process::id()),
            true,
            tmp.path().join("tpm"),
            slot,
        )
        .with_verifier(verifier);
        let key_path = key_store.key_path("guarded_k");
        let encoded = encode_tpm_key_file(UnlockPolicy::BiometryAny, b"priv", b"pub");
        write_file_atomic(&key_path, &encoded).unwrap();
        allow.store(false, Ordering::SeqCst);
        assert_eq!(
            key_store
                .sign("guarded_k", b"msg", &KeyOptions::default())
                .unwrap_err()
                .code,
            "E_PRESENCE"
        );
        assert_eq!(*last_policy.lock().unwrap(), UnlockPolicy::BiometryAny);
        assert_eq!(
            key_store
                .delete("guarded_k", &KeyOptions::default())
                .unwrap_err()
                .code,
            "E_PRESENCE"
        );
    }
}
