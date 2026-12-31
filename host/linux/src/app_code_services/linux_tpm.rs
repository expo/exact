//! Linux TPM 2.0 hardware-key backend via `tss2` (`libtss2-tctildr.so.0`) (LLP 1279 step 5d).
//!
//! Creates non-exportable NIST P-256 keys under the TPM 2.0 Owner Storage Primary Key (`fixedTPM |
//! fixedParent | sensitiveDataOrigin`), persists only TPM-wrapped `TPM2B_PRIVATE` / `TPM2B_PUBLIC`
//! blobs (useless without the physical TPM), and executes `TPM2_Sign` (ECDSA-SHA256) and
//! `TPM2_ECDH_ZGen` (ECDH / ECIES) inside the TPM.
//!
//! When no TPM 2.0 device exists, the current user cannot open `/dev/tpmrm0` or `/dev/tpm0`, or
//! `libtss2-tctildr.so.0` is absent, every operation fails cleanly with `E_UNSUPPORTED` and the
//! exact diagnostic reason.

use super::crypto_util::{
    decode_tpm_key_file, ecies_decrypt_with_ecdh, encode_tpm_key_file, parse_uncompressed_p256,
    write_file_atomic,
};
use super::linux_dbus::{load_sym, open_so};
use super::tpm2_wire::{
    check_tpm2_response, create_child_p256, create_primary, ecdh_zgen,
    extract_p256_public_from_tpm2b, flush_context, load_child, sign_sha256, Tpm2Transport,
};
use exact_service_secrets::native::{
    HardwareKeyStore, KeyInfo, KeyOptions, SecretError, UnlockPolicy,
};
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_char, c_void, CString},
    fs::{self, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
    ptr,
    sync::{Mutex, OnceLock},
};

const TCTI_TIMEOUT_BLOCK: i32 = -1;

#[repr(C)]
struct TctiCommonV1 {
    magic: u64,
    version: u32,
    transmit: Option<unsafe extern "C" fn(*mut c_void, usize, *const u8) -> u32>,
    receive: Option<unsafe extern "C" fn(*mut c_void, *mut usize, *mut u8, i32) -> u32>,
    finalize: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[derive(Clone, Copy)]
struct Tss2Api {
    tcti_init: unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> u32,
    tcti_finalize: unsafe extern "C" fn(*mut *mut c_void),
}

unsafe impl Send for Tss2Api {}
unsafe impl Sync for Tss2Api {}

static CACHED_TSS2: OnceLock<Result<Tss2Api, String>> = OnceLock::new();

impl Tss2Api {
    fn load() -> Result<Self, String> {
        CACHED_TSS2
            .get_or_init(|| {
                let lib = open_so(c"libtss2-tctildr.so.0").map_err(|e| {
                    format!(
                        "tss2 TCTI loader (libtss2-tctildr.so.0) is not installed ({e}); \
                         install libtss2-tctildr0"
                    )
                })?;
                unsafe {
                    Ok(Self {
                        tcti_init: load_sym(lib, c"Tss2_TctiLdr_Initialize")?,
                        tcti_finalize: load_sym(lib, c"Tss2_TctiLdr_Finalize")?,
                    })
                }
            })
            .clone()
    }
}

/// Probes whether this Linux machine has a TPM 2.0 device openable by the current user and `tss2`
/// installed. Returns the TCTI configuration string on success, or an actionable reason on error.
pub fn probe_tpm() -> Result<String, String> {
    let conf = if let Ok(custom) = std::env::var("TSS2_TCTI") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            trimmed.to_owned()
        } else {
            probe_tpm_device_path()?
        }
    } else {
        probe_tpm_device_path()?
    };
    let _ = Tss2Api::load()?;
    Ok(conf)
}

fn probe_tpm_device_path() -> Result<String, String> {
    let mut saw_perm_denied: Option<&str> = None;
    let mut saw_other: Option<String> = None;
    for path in ["/dev/tpmrm0", "/dev/tpm0"] {
        if !Path::new(path).exists() {
            continue;
        }
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(_) => return Ok(format!("device:{path}")),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                saw_perm_denied.get_or_insert(path);
            }
            Err(e) => {
                saw_other.get_or_insert(format!("{path}: {e}"));
            }
        }
    }
    if let Some(path) = saw_perm_denied {
        Err(format!(
            "TPM 2.0 device {path} exists but cannot be opened by the current user \
             (add the user to the `tss` group or grant read/write access to {path})"
        ))
    } else if let Some(detail) = saw_other {
        Err(format!("TPM 2.0 device cannot be opened ({detail})"))
    } else {
        Err("no TPM 2.0 device (/dev/tpmrm0 or /dev/tpm0) is present on this machine".into())
    }
}

struct TctiConn {
    api: Tss2Api,
    ctx: *mut c_void,
}

impl TctiConn {
    fn open() -> Result<Self, SecretError> {
        let conf = probe_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let api = Tss2Api::load().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let conf_c = CString::new(conf)
            .map_err(|_| SecretError::new("E_UNSUPPORTED", "invalid TSS2_TCTI value"))?;
        let mut ctx: *mut c_void = ptr::null_mut();
        let rc = unsafe { (api.tcti_init)(conf_c.as_ptr(), &mut ctx) };
        if rc != 0 || ctx.is_null() {
            return Err(SecretError::new(
                "E_UNSUPPORTED",
                format!("Tss2_TctiLdr_Initialize failed with TPM/TSS rc=0x{rc:08x}"),
            ));
        }
        Ok(Self { api, ctx })
    }
}

impl Tpm2Transport for TctiConn {
    fn transact(&self, cmd: &[u8]) -> Result<Vec<u8>, SecretError> {
        let v1 = unsafe { &*self.ctx.cast::<TctiCommonV1>() };
        let transmit = v1
            .transmit
            .ok_or_else(|| SecretError::new("E_UNSUPPORTED", "TCTI transmit function missing"))?;
        let receive = v1
            .receive
            .ok_or_else(|| SecretError::new("E_UNSUPPORTED", "TCTI receive function missing"))?;
        let rc = unsafe { transmit(self.ctx, cmd.len(), cmd.as_ptr()) };
        if rc != 0 {
            return Err(SecretError::new(
                "E_CRYPTO",
                format!("TPM2 transmit failed: rc=0x{rc:08x}"),
            ));
        }
        let mut buf = vec![0u8; 4096];
        let mut size = buf.len();
        let rc = unsafe { receive(self.ctx, &mut size, buf.as_mut_ptr(), TCTI_TIMEOUT_BLOCK) };
        if rc != 0 {
            return Err(SecretError::new(
                "E_CRYPTO",
                format!("TPM2 receive failed: rc=0x{rc:08x}"),
            ));
        }
        buf.truncate(size);
        check_tpm2_response(&buf)?;
        Ok(buf)
    }
}

impl Drop for TctiConn {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe { (self.api.tcti_finalize)(&mut self.ctx) };
        }
    }
}

/// Per-session Linux TPM 2.0 hardware-key store (P12).
pub struct LinuxTpmKeyStore {
    app_id: String,
    key_dir: PathBuf,
    lock: Mutex<()>,
}

impl LinuxTpmKeyStore {
    pub fn new(app_id: String, key_dir: PathBuf) -> Self {
        Self {
            app_id,
            key_dir,
            lock: Mutex::new(()),
        }
    }

    fn key_path(&self, name: &str) -> PathBuf {
        let mut h = Sha256::new();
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

    fn read_key_pair(&self, name: &str) -> Result<Option<(Vec<u8>, Vec<u8>)>, SecretError> {
        let path = self.key_path(name);
        match fs::read(&path) {
            Ok(bytes) => {
                let (_, priv_blob, pub_blob) = decode_tpm_key_file(&bytes)?;
                Ok(Some((priv_blob, pub_blob)))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(SecretError::new(
                "E_IO",
                format!("read TPM key `{name}`: {e}"),
            )),
        }
    }

    fn check_unlock(&self, options: &KeyOptions) -> Result<(), SecretError> {
        if options.unlock != UnlockPolicy::None {
            return Err(SecretError::new(
                "E_UNSUPPORTED",
                "Linux TPM 2.0 hardware keys do not support biometric/passcode unlock policies",
            ));
        }
        Ok(())
    }

    fn with_loaded_key<T>(
        &self,
        name: &str,
        f: impl FnOnce(&TctiConn, u32) -> Result<T, SecretError>,
    ) -> Result<T, SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = TctiConn::open()?;
        let Some((priv_blob, pub_blob)) = self.read_key_pair(name)? else {
            return Err(SecretError::new(
                "E_NOT_FOUND",
                format!("key `{name}` not found"),
            ));
        };
        let primary = create_primary(&conn)?;
        let loaded = load_child(&conn, primary, &priv_blob, &pub_blob);
        let res = match loaded {
            Ok(key_handle) => {
                let r = f(&conn, key_handle);
                flush_context(&conn, key_handle);
                r
            }
            Err(e) => Err(e),
        };
        flush_context(&conn, primary);
        res
    }
}

impl HardwareKeyStore for LinuxTpmKeyStore {
    fn make(&self, name: &str, options: &KeyOptions) -> Result<KeyInfo, SecretError> {
        self.check_unlock(options)?;
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = TctiConn::open()?;
        let primary = create_primary(&conn)?;
        let created = create_child_p256(&conn, primary);
        flush_context(&conn, primary);
        let (priv_blob, pub_blob) = created?;
        let public_key = extract_p256_public_from_tpm2b(&pub_blob)?;
        let path = self.key_path(name);
        let encoded = encode_tpm_key_file(UnlockPolicy::None, &priv_blob, &pub_blob);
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
        probe_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
        let Some((_, pub_blob)) = self.read_key_pair(name)? else {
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
        self.check_unlock(options)?;
        let digest: [u8; 32] = Sha256::digest(data).into();
        self.with_loaded_key(name, |conn, key| sign_sha256(conn, key, &digest))
    }

    fn decrypt(
        &self,
        name: &str,
        ciphertext: &[u8],
        options: &KeyOptions,
    ) -> Result<Vec<u8>, SecretError> {
        self.check_unlock(options)?;
        ecies_decrypt_with_ecdh(ciphertext, |eph_pub| self.agree(name, eph_pub, options))
    }

    fn agree(
        &self,
        name: &str,
        peer_public_key: &[u8],
        options: &KeyOptions,
    ) -> Result<Vec<u8>, SecretError> {
        self.check_unlock(options)?;
        let (x, y) = parse_uncompressed_p256(peer_public_key)?;
        self.with_loaded_key(name, |conn, key| ecdh_zgen(conn, key, x, y))
    }

    fn delete(&self, name: &str, _options: &KeyOptions) -> Result<(), SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        probe_tpm().map_err(|why| SecretError::new("E_UNSUPPORTED", why))?;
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
}
