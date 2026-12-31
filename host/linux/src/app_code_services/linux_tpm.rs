//! Linux TPM 2.0 hardware-key backend via `tss2` (`libtss2-tctildr.so.0`) (LLP 1279 step 5d).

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
                    format!("tss2 TCTI loader (libtss2-tctildr.so.0) is not installed ({e}); install libtss2-tctildr0")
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

pub fn probe_tpm() -> Result<String, String> {
    let conf = std::env::var("TSS2_TCTI")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map_or_else(probe_tpm_device_path, Ok)?;
    let _ = Tss2Api::load()?;
    Ok(conf)
}

fn probe_tpm_device_path() -> Result<String, String> {
    let (mut perm, mut other) = (None, None);
    for path in ["/dev/tpmrm0", "/dev/tpm0"] {
        if !Path::new(path).exists() {
            continue;
        }
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(_) => return Ok(format!("device:{path}")),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                perm.get_or_insert(path);
            }
            Err(e) => {
                other.get_or_insert(format!("{path}: {e}"));
            }
        }
    }
    if let Some(p) = perm {
        Err(format!("TPM 2.0 device {p} exists but cannot be opened by the current user (add user to `tss` group)"))
    } else if let Some(d) = other {
        Err(format!("TPM 2.0 device cannot be opened ({d})"))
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
        let conf = probe_tpm().map_err(|w| SecretError::new("E_UNSUPPORTED", w))?;
        let api = Tss2Api::load().map_err(|w| SecretError::new("E_UNSUPPORTED", w))?;
        let conf_c = CString::new(conf)
            .map_err(|_| SecretError::new("E_UNSUPPORTED", "invalid TSS2_TCTI value"))?;
        let mut ctx = ptr::null_mut();
        let rc = unsafe { (api.tcti_init)(conf_c.as_ptr(), &mut ctx) };
        if rc != 0 || ctx.is_null() {
            return Err(SecretError::new(
                "E_UNSUPPORTED",
                format!("Tss2_TctiLdr_Initialize failed: rc=0x{rc:08x}"),
            ));
        }
        Ok(Self { api, ctx })
    }
}

impl Tpm2Transport for TctiConn {
    fn transact(&self, cmd: &[u8]) -> Result<Vec<u8>, SecretError> {
        let v1 = unsafe { &*self.ctx.cast::<TctiCommonV1>() };
        let tx = v1
            .transmit
            .ok_or_else(|| SecretError::new("E_UNSUPPORTED", "TCTI transmit missing"))?;
        let rx = v1
            .receive
            .ok_or_else(|| SecretError::new("E_UNSUPPORTED", "TCTI receive missing"))?;
        let rc = unsafe { tx(self.ctx, cmd.len(), cmd.as_ptr()) };
        if rc != 0 {
            return Err(SecretError::new(
                "E_CRYPTO",
                format!("TPM2 transmit failed: rc=0x{rc:08x}"),
            ));
        }
        let (mut buf, mut size) = (vec![0u8; 4096], 4096usize);
        let rc = unsafe { rx(self.ctx, &mut size, buf.as_mut_ptr(), -1) };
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
        let hex: String = h.finalize()[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.key_dir.join(format!("{hex}.tpm2key"))
    }

    fn read_key_pair(&self, name: &str) -> Result<Option<(Vec<u8>, Vec<u8>)>, SecretError> {
        match fs::read(self.key_path(name)) {
            Ok(bytes) => decode_tpm_key_file(&bytes).map(|(_, pr, pu)| Some((pr, pu))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(SecretError::new(
                "E_IO",
                format!("read TPM key `{name}`: {e}"),
            )),
        }
    }

    fn check_unlock(&self, o: &KeyOptions) -> Result<(), SecretError> {
        if o.unlock != UnlockPolicy::None {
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
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = TctiConn::open()?;
        let (priv_b, pub_b) = self
            .read_key_pair(name)?
            .ok_or_else(|| SecretError::new("E_NOT_FOUND", format!("key `{name}` not found")))?;
        let primary = create_primary(&conn)?;
        let res = load_child(&conn, primary, &priv_b, &pub_b).and_then(|kh| {
            let r = f(&conn, kh);
            flush_context(&conn, kh);
            r
        });
        flush_context(&conn, primary);
        res
    }
}

impl HardwareKeyStore for LinuxTpmKeyStore {
    fn make(&self, name: &str, o: &KeyOptions) -> Result<KeyInfo, SecretError> {
        self.check_unlock(o)?;
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = TctiConn::open()?;
        let primary = create_primary(&conn)?;
        let created = create_child_p256(&conn, primary);
        flush_context(&conn, primary);
        let (priv_b, pub_b) = created?;
        let public_key = extract_p256_public_from_tpm2b(&pub_b)?;
        write_file_atomic(
            &self.key_path(name),
            &encode_tpm_key_file(UnlockPolicy::None, &priv_b, &pub_b),
        )
        .map_err(|e| SecretError::new("E_IO", format!("cannot save TPM wrapped key: {e}")))?;
        Ok(KeyInfo {
            public_key,
            hardware_backed: true,
            strong_box: true,
        })
    }

    fn public_key(&self, name: &str, _: &KeyOptions) -> Result<Option<KeyInfo>, SecretError> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        probe_tpm().map_err(|w| SecretError::new("E_UNSUPPORTED", w))?;
        let Some((_, pub_b)) = self.read_key_pair(name)? else {
            return Ok(None);
        };
        Ok(Some(KeyInfo {
            public_key: extract_p256_public_from_tpm2b(&pub_b)?,
            hardware_backed: true,
            strong_box: true,
        }))
    }

    fn sign(&self, name: &str, data: &[u8], o: &KeyOptions) -> Result<Vec<u8>, SecretError> {
        self.check_unlock(o)?;
        let digest: [u8; 32] = Sha256::digest(data).into();
        self.with_loaded_key(name, |conn, key| sign_sha256(conn, key, &digest))
    }

    fn decrypt(&self, name: &str, ct: &[u8], o: &KeyOptions) -> Result<Vec<u8>, SecretError> {
        self.check_unlock(o)?;
        ecies_decrypt_with_ecdh(ct, |eph_pub| self.agree(name, eph_pub, o))
    }

    fn agree(&self, name: &str, peer: &[u8], o: &KeyOptions) -> Result<Vec<u8>, SecretError> {
        self.check_unlock(o)?;
        let (x, y) = parse_uncompressed_p256(peer)?;
        self.with_loaded_key(name, |conn, key| ecdh_zgen(conn, key, x, y))
    }

    fn delete(&self, name: &str, _: &KeyOptions) -> Result<(), SecretError> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        probe_tpm().map_err(|w| SecretError::new("E_UNSUPPORTED", w))?;
        match fs::remove_file(self.key_path(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SecretError::new(
                "E_IO",
                format!("cannot delete TPM key `{name}`: {e}"),
            )),
        }
    }
}
