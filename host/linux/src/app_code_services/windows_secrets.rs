//! Windows Credential Manager + DPAPI secrets store, Platform Crypto Provider (TPM 2.0) P-256
//! hardware keys, and Windows Hello presence verification (LLP 1279 step 5d, P12).
//!
//! - Small secrets (`<= 2,560` bytes) are stored in Windows Credential Manager (`CredWriteW` /
//!   `CredReadW` / `CredDeleteW`) under `exact:<app_id>:<name>`.
//! - Secrets larger than `2,560` bytes are encrypted with Windows DPAPI (`CryptProtectData` /
//!   `CryptUnprotectData`, bound to the user account and app+name entropy) with no Exact size cap.
//! - Hardware keys live in `Microsoft Platform Crypto Provider` (TPM via `ncrypt.dll`), with
//!   Windows Hello (`Windows.Security.Credentials.UI.UserConsentVerifier`) when the author asks
//!   for user presence (`UnlockPolicy != None`).

use super::crypto_util::{ecies_decrypt_with_ecdh, parse_uncompressed_p256};
use super::tpm2_wire::{
    check_tpm2_response, create_child_p256, ecdh_zgen, extract_p256_public_from_tpm2b,
    flush_context, load_child, sign_sha256, Tpm2Transport, WINDOWS_PCP_SRK_HANDLE,
};
use exact_service_secrets::native::{
    Accessible, HardwareKeyStore, KeyInfo, KeyOptions, NativeSecretStore, SecretError,
    SecretOptions, UnlockPolicy,
};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs,
    path::PathBuf,
    ptr,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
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

fn require_windows_hello(unlock: UnlockPolicy, prompt: Option<&str>) -> Result<(), SecretError> {
    if unlock == UnlockPolicy::None {
        return Ok(());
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
    let result = unsafe { winrt_request_hello_verification(msg) }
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

unsafe fn wait_async_u32(op: *mut c_void) -> Result<u32, String> {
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
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut status = 0u32;
    loop {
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
        if Instant::now() >= deadline {
            com_release(info);
            return Err("Windows Hello timed out".into());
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
        let r = wait_async_u32(op);
        com_release(op);
        r
    };
    if should_uninit {
        (rt.ro_uninit)();
    }
    res
}

unsafe fn winrt_request_hello_verification(prompt: &str) -> Result<u32, String> {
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
    let mut factory: *mut c_void = ptr::null_mut();
    let hr = (rt.ro_get_factory)(class_hstr, &IID_USER_CONSENT_STATICS, &mut factory);
    (rt.win_delete_str)(class_hstr);
    if hr < 0 || factory.is_null() {
        if should_uninit {
            (rt.ro_uninit)();
        }
        return Err(format!(
            "UserConsentVerifier unavailable (hr=0x{:08x})",
            hr as u32
        ));
    }
    let msg_w: Vec<u16> = prompt.encode_utf16().collect();
    let mut msg_hstr: *mut c_void = ptr::null_mut();
    let hr = (rt.win_create_str)(msg_w.as_ptr(), msg_w.len() as u32, &mut msg_hstr);
    if hr < 0 {
        com_release(factory);
        if should_uninit {
            (rt.ro_uninit)();
        }
        return Err(format!(
            "WindowsCreateString(prompt) failed: 0x{:08x}",
            hr as u32
        ));
    }
    let vtbl = *(factory as *const *const usize);
    let req_fn: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtbl.add(7));
    let mut op: *mut c_void = ptr::null_mut();
    let hr = req_fn(factory, msg_hstr, &mut op);
    (rt.win_delete_str)(msg_hstr);
    com_release(factory);
    let res = if hr < 0 || op.is_null() {
        Err(format!(
            "RequestVerificationAsync failed: 0x{:08x}",
            hr as u32
        ))
    } else {
        let r = wait_async_u32(op);
        com_release(op);
        r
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
    lock: Mutex<()>,
}

impl WindowsSecretStore {
    pub fn new(app_id: String, dev: bool, dpapi_dir: PathBuf) -> Self {
        Self {
            app_id,
            dev,
            dpapi_dir,
            lock: Mutex::new(()),
        }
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

    fn delete_cred(&self, target: &str) {
        let target_w = to_wide(target);
        unsafe {
            let _ = CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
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
        fs::create_dir_all(&self.dpapi_dir).map_err(|e| {
            SecretError::new("E_UNAVAILABLE", format!("create DPAPI secret dir: {e}"))
        })?;
        let path = self.dpapi_path(name);
        let tmp = path.with_extension("dpapi.tmp");
        fs::write(&tmp, &protected).map_err(|e| {
            SecretError::new("E_UNAVAILABLE", format!("write DPAPI secret blob: {e}"))
        })?;
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            SecretError::new("E_UNAVAILABLE", format!("commit DPAPI secret blob: {e}"))
        })?;
        Ok(())
    }

    fn read_dpapi(&self, target: &str, name: &str) -> Result<Option<Vec<u8>>, SecretError> {
        let path = self.dpapi_path(name);
        let Ok(mut protected) = fs::read(&path) else {
            return Ok(None);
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
}

impl NativeSecretStore for WindowsSecretStore {
    fn read(&self, name: &str, options: &SecretOptions) -> Result<Option<Vec<u8>>, SecretError> {
        require_windows_hello(options.unlock, options.prompt.as_deref())?;
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let target = self.target_name(name);
        if let Some(bytes) = self.read_cred(&target)? {
            return Ok(Some(bytes));
        }
        self.read_dpapi(&target, name)
    }

    fn write(&self, name: &str, value: &[u8], options: &SecretOptions) -> Result<(), SecretError> {
        require_windows_hello(options.unlock, options.prompt.as_deref())?;
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let target = self.target_name(name);
        if value.len() <= CRED_MAX_BLOB_BYTES
            && self.write_cred(&target, value, options.accessible)?
        {
            let _ = fs::remove_file(self.dpapi_path(name));
        } else {
            self.write_dpapi(&target, name, value)?;
            self.delete_cred(&target);
        }
        Ok(())
    }

    fn delete(&self, name: &str, options: &SecretOptions) -> Result<(), SecretError> {
        require_windows_hello(options.unlock, options.prompt.as_deref())?;
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let target = self.target_name(name);
        self.delete_cred(&target);
        let _ = fs::remove_file(self.dpapi_path(name));
        Ok(())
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
/// ECIES decryption inside the TPM silicon, gated by Windows Hello when `UnlockPolicy != None`.
pub struct WindowsTpmKeyStore {
    app_id: String,
    dev: bool,
    key_dir: PathBuf,
    lock: Mutex<()>,
}

impl WindowsTpmKeyStore {
    pub fn new(app_id: String, dev: bool) -> Self {
        let key_dir =
            super::app_data_dir(&super::AppIdentity::new(app_id.clone(), dev)).join("tpm2");
        Self::new_in_dir(app_id, dev, key_dir)
    }

    pub fn new_in_dir(app_id: String, dev: bool, key_dir: PathBuf) -> Self {
        Self {
            app_id,
            dev,
            key_dir,
            lock: Mutex::new(()),
        }
    }

    fn key_paths(&self, name: &str) -> (PathBuf, PathBuf) {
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
        (
            self.key_dir.join(format!("{hex}.tpm2priv")),
            self.key_dir.join(format!("{hex}.tpm2pub")),
        )
    }

    fn with_loaded_key<T>(
        &self,
        name: &str,
        f: impl FnOnce(&TbsSession, u32) -> Result<T, SecretError>,
    ) -> Result<T, SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let tbs = TbsSession::open()?;
        let (priv_path, pub_path) = self.key_paths(name);
        let priv_blob = fs::read(&priv_path)
            .map_err(|_| SecretError::new("E_NOT_FOUND", format!("key `{name}` not found")))?;
        let pub_blob = fs::read(&pub_path)
            .map_err(|_| SecretError::new("E_NOT_FOUND", format!("key `{name}` not found")))?;
        let key_handle = load_child(&tbs, WINDOWS_PCP_SRK_HANDLE, &priv_blob, &pub_blob)?;
        let res = f(&tbs, key_handle);
        flush_context(&tbs, key_handle);
        res
    }
}

impl HardwareKeyStore for WindowsTpmKeyStore {
    fn make(&self, name: &str, options: &KeyOptions) -> Result<KeyInfo, SecretError> {
        require_windows_hello(options.unlock, options.prompt.as_deref())?;
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let tbs = TbsSession::open()?;
        let (priv_blob, pub_blob) = create_child_p256(&tbs, WINDOWS_PCP_SRK_HANDLE)?;
        let public_key = extract_p256_public_from_tpm2b(&pub_blob)?;
        fs::create_dir_all(&self.key_dir).map_err(|e| {
            SecretError::new("E_UNAVAILABLE", format!("cannot create TPM key dir: {e}"))
        })?;
        let (priv_path, pub_path) = self.key_paths(name);
        fs::write(&priv_path, &priv_blob).map_err(|e| {
            SecretError::new("E_UNAVAILABLE", format!("cannot save TPM wrapped key: {e}"))
        })?;
        fs::write(&pub_path, &pub_blob).map_err(|e| {
            SecretError::new("E_UNAVAILABLE", format!("cannot save TPM public key: {e}"))
        })?;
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
        let (_, pub_path) = self.key_paths(name);
        let Ok(pub_blob) = fs::read(&pub_path) else {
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
        require_windows_hello(options.unlock, options.prompt.as_deref())?;
        let digest: [u8; 32] = Sha256::digest(data).into();
        self.with_loaded_key(name, |tbs, key| sign_sha256(tbs, key, &digest))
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
        require_windows_hello(options.unlock, options.prompt.as_deref())?;
        let (x, y) = parse_uncompressed_p256(peer_public_key)?;
        self.with_loaded_key(name, |tbs, key| ecdh_zgen(tbs, key, x, y))
    }

    fn delete(&self, name: &str, _options: &KeyOptions) -> Result<(), SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        probe_windows_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let (priv_path, pub_path) = self.key_paths(name);
        let _ = fs::remove_file(priv_path);
        let _ = fs::remove_file(pub_path);
        Ok(())
    }
}

#[cfg(test)]
mod dev_isolation_tests {
    use super::*;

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
        assert_ne!(prod_k.key_paths("sig"), dev_k.key_paths("sig"));
    }
}
