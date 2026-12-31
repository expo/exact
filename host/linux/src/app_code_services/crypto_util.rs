//! Shared P-256 signature DER encoding and ECIES-X9.63-SHA256-AES128-GCM decryption helpers for
//! Linux TPM2 and Windows Platform Crypto Provider hardware keys (LLP 1279 step 5d).

use exact_service_secrets::native::{SecretError, UnlockPolicy};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_128_GCM};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const TPM_KEY_FILE_MAGIC: &[u8; 8] = b"EXACTK01";
const SECRET_ENVELOPE_MAGIC: &[u8; 8] = b"EXACTS01";
static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Encodes raw big-endian P-256 `(r, s)` integers as an ASN.1 DER `ECDSA-Sig-Value`.
pub fn ecdsa_rs_to_der(r: &[u8], s: &[u8]) -> Vec<u8> {
    fn encode_int(val: &[u8]) -> Vec<u8> {
        let mut trimmed = val;
        while trimmed.len() > 1 && trimmed[0] == 0 {
            trimmed = &trimmed[1..];
        }
        let needs_pad = trimmed.first().is_some_and(|&b| b & 0x80 != 0);
        let len = trimmed.len() + usize::from(needs_pad);
        let mut out = Vec::with_capacity(2 + len);
        out.push(0x02);
        out.push(len as u8);
        if needs_pad {
            out.push(0x00);
        }
        out.extend_from_slice(trimmed);
        out
    }

    let r_der = encode_int(r);
    let s_der = encode_int(s);
    let seq_len = r_der.len() + s_der.len();
    let mut out = Vec::with_capacity(2 + seq_len);
    out.push(0x30);
    out.push(seq_len as u8);
    out.extend_from_slice(&r_der);
    out.extend_from_slice(&s_der);
    out
}

/// Validates and splits a 65-byte uncompressed X9.63 P-256 public key (`0x04 || X(32) || Y(32)`).
pub fn parse_uncompressed_p256(key: &[u8]) -> Result<(&[u8], &[u8]), SecretError> {
    if key.len() != 65 || key[0] != 0x04 {
        return Err(SecretError::new(
            "E_INVALID",
            "expected a 65-byte uncompressed X9.63 P-256 public key (0x04 || X || Y)",
        ));
    }
    Ok((&key[1..33], &key[33..65]))
}

/// Decrypts an ECIES-X9.63-SHA256-AES128-GCM ciphertext (`eph_pub(65) || ct || tag(16)`) using a
/// hardware-computed 32-byte ECDH shared secret so the private key never leaves secure hardware.
pub fn ecies_decrypt_with_ecdh(
    ciphertext: &[u8],
    agree: impl FnOnce(&[u8]) -> Result<Vec<u8>, SecretError>,
) -> Result<Vec<u8>, SecretError> {
    if ciphertext.len() < 65 + 16 {
        return Err(SecretError::new(
            "E_INVALID",
            "ECIES ciphertext too short (need 65-byte ephemeral public key + 16-byte tag)",
        ));
    }
    let (eph_bytes, ct_and_tag) = ciphertext.split_at(65);
    let _ = parse_uncompressed_p256(eph_bytes)?;
    let shared = agree(eph_bytes)?;
    let mut key_and_iv = [0u8; 32];
    x963_kdf_sha256(&shared, eph_bytes, &mut key_and_iv);
    let key = LessSafeKey::new(
        UnboundKey::new(&AES_128_GCM, &key_and_iv[..16])
            .map_err(|_| SecretError::new("E_CRYPTO", "AES-128-GCM key setup failed"))?,
    );
    let nonce = Nonce::try_assume_unique_for_key(&key_and_iv[16..28])
        .map_err(|_| SecretError::new("E_CRYPTO", "AES-128-GCM nonce setup failed"))?;
    let mut buf = ct_and_tag.to_vec();
    let plain = key
        .open_in_place(nonce, Aad::empty(), &mut buf)
        .map_err(|_| SecretError::new("E_CRYPTO", "ECIES decryption failed"))?;
    Ok(plain.to_vec())
}

fn x963_kdf_sha256(shared_secret: &[u8], shared_info: &[u8], out: &mut [u8]) {
    let mut counter: u32 = 1;
    let mut written = 0;
    while written < out.len() {
        let mut hasher = Sha256::new();
        hasher.update(shared_secret);
        hasher.update(counter.to_be_bytes());
        hasher.update(shared_info);
        let digest = hasher.finalize();
        let take = (out.len() - written).min(digest.len());
        out[written..written + take].copy_from_slice(&digest[..take]);
        written += take;
        counter += 1;
    }
}

/// Returns the stricter of a stored item's unlock policy and a caller's requested policy so an
/// item created with user-presence protection can never be read or used by a call omitting it.
pub fn stricter_unlock_policy(stored: UnlockPolicy, requested: UnlockPolicy) -> UnlockPolicy {
    let rank = |p: UnlockPolicy| -> u8 {
        match p {
            UnlockPolicy::None => 0,
            UnlockPolicy::UserPresence => 1,
            UnlockPolicy::DevicePasscode => 2,
            UnlockPolicy::BiometryAny => 3,
            UnlockPolicy::BiometryCurrentSet => 4,
        }
    };
    if rank(stored) >= rank(requested) {
        stored
    } else {
        requested
    }
}

/// Wraps a secret payload with its persisted [`UnlockPolicy`] header (`EXACTS01 || unlock || data`).
pub fn encode_secret_envelope(unlock: UnlockPolicy, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SECRET_ENVELOPE_MAGIC.len() + 1 + payload.len());
    out.extend_from_slice(SECRET_ENVELOPE_MAGIC);
    out.push(unlock as u8);
    out.extend_from_slice(payload);
    out
}

/// Decodes a persisted secret envelope, returning `(stored_unlock, payload)`. Legacy unframed
/// blobs written prior to envelope framing decode as `(UnlockPolicy::None, raw)`.
pub fn decode_secret_envelope(raw: &[u8]) -> Result<(UnlockPolicy, Vec<u8>), SecretError> {
    if let Some(rest) = raw.strip_prefix(SECRET_ENVELOPE_MAGIC) {
        let (&code, payload) = rest
            .split_first()
            .ok_or_else(|| SecretError::new("E_IO", "stored secret envelope is truncated"))?;
        let policy = UnlockPolicy::from_code(code).ok_or_else(|| {
            SecretError::new(
                "E_IO",
                format!("unknown stored secret unlock policy {code}"),
            )
        })?;
        return Ok((policy, payload.to_vec()));
    }
    Ok((UnlockPolicy::None, raw.to_vec()))
}

/// Encodes a TPM key pair and its unlock policy into ONE atomic file payload (`EXACTK01`).
pub fn encode_tpm_key_file(unlock: UnlockPolicy, priv_blob: &[u8], pub_blob: &[u8]) -> Vec<u8> {
    let mut out =
        Vec::with_capacity(TPM_KEY_FILE_MAGIC.len() + 1 + 4 + priv_blob.len() + 4 + pub_blob.len());
    out.extend_from_slice(TPM_KEY_FILE_MAGIC);
    out.push(unlock as u8);
    out.extend_from_slice(&(priv_blob.len() as u32).to_le_bytes());
    out.extend_from_slice(priv_blob);
    out.extend_from_slice(&(pub_blob.len() as u32).to_le_bytes());
    out.extend_from_slice(pub_blob);
    out
}

/// Decodes a single-file TPM key pair encoded by [`encode_tpm_key_file`].
pub fn decode_tpm_key_file(bytes: &[u8]) -> Result<(UnlockPolicy, Vec<u8>, Vec<u8>), SecretError> {
    let Some(rest) = bytes.strip_prefix(TPM_KEY_FILE_MAGIC) else {
        return Err(SecretError::new("E_IO", "invalid TPM key file magic"));
    };
    if rest.len() < 1 + 4 {
        return Err(SecretError::new("E_IO", "truncated TPM key file"));
    }
    let policy = UnlockPolicy::from_code(rest[0]).ok_or_else(|| {
        SecretError::new("E_IO", format!("unknown TPM key unlock policy {}", rest[0]))
    })?;
    let priv_len = u32::from_le_bytes(rest[1..5].try_into().unwrap()) as usize;
    let after_priv_len = &rest[5..];
    if after_priv_len.len() < priv_len + 4 {
        return Err(SecretError::new("E_IO", "truncated TPM private key blob"));
    }
    let priv_blob = after_priv_len[..priv_len].to_vec();
    let pub_hdr = &after_priv_len[priv_len..];
    let pub_len = u32::from_le_bytes(pub_hdr[..4].try_into().unwrap()) as usize;
    let pub_rest = &pub_hdr[4..];
    if pub_rest.len() != pub_len {
        return Err(SecretError::new(
            "E_IO",
            "truncated or trailing TPM public key blob",
        ));
    }
    Ok((policy, priv_blob, pub_rest.to_vec()))
}

/// Writes `data` to `path` atomically by writing + syncing a unique sibling temp file and
/// replacing `path` via rename (`MoveFileExW` on Windows, `fs::rename` on Unix).
pub fn write_file_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "atomic write path has no parent",
        )
    })?;
    fs::create_dir_all(parent)?;
    let stem = path.file_name().and_then(|s| s.to_str()).unwrap_or("exact");
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{stem}.tmp.{}.{seq}", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let replace_res = replace_file_atomic(&tmp, path);
    if replace_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    replace_res
}

#[cfg(not(windows))]
fn replace_file_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::rename(src, dst)
}

#[cfg(windows)]
fn replace_file_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new_name: *const u16, flags: u32) -> i32;
    }
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    let src_w: Vec<u16> = src.as_os_str().encode_wide().chain([0]).collect();
    let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain([0]).collect();
    if unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b13_b14_single_tpm_key_file_and_secret_envelope_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.tpm2key");
        let encoded = encode_tpm_key_file(UnlockPolicy::UserPresence, b"priv-1", b"pub-1");
        write_file_atomic(&path, &encoded).unwrap();
        let (pol, pr, pu) = decode_tpm_key_file(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(pol, UnlockPolicy::UserPresence);
        assert_eq!(pr, b"priv-1");
        assert_eq!(pu, b"pub-1");
        // Atomic replace overwrites cleanly without leaving temp files behind.
        let encoded2 = encode_tpm_key_file(UnlockPolicy::BiometryCurrentSet, b"priv-22", b"pub-2");
        write_file_atomic(&path, &encoded2).unwrap();
        let (pol2, pr2, pu2) = decode_tpm_key_file(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(pol2, UnlockPolicy::BiometryCurrentSet);
        assert_eq!(pr2, b"priv-22");
        assert_eq!(pu2, b"pub-2");
        let entries: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(entries.len(), 1, "no temp files left behind");

        // Secret envelope preserves stored policy even if payload starts with magic bytes.
        let raw_payload = b"EXACTS01raw";
        let env = encode_secret_envelope(UnlockPolicy::UserPresence, raw_payload);
        let (spol, dec) = decode_secret_envelope(&env).unwrap();
        assert_eq!(spol, UnlockPolicy::UserPresence);
        assert_eq!(dec, raw_payload);

        // Stricter policy never downgrades stored UserPresence when caller passes None.
        assert_eq!(
            stricter_unlock_policy(UnlockPolicy::UserPresence, UnlockPolicy::None),
            UnlockPolicy::UserPresence
        );
        assert_eq!(
            stricter_unlock_policy(UnlockPolicy::None, UnlockPolicy::BiometryAny),
            UnlockPolicy::BiometryAny
        );
        assert_eq!(
            stricter_unlock_policy(UnlockPolicy::UserPresence, UnlockPolicy::BiometryCurrentSet),
            UnlockPolicy::BiometryCurrentSet
        );
    }
}
