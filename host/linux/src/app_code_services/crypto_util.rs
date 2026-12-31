//! Shared P-256 signature DER encoding and ECIES-X9.63-SHA256-AES128-GCM decryption helpers for
//! Linux TPM2 and Windows Platform Crypto Provider hardware keys (LLP 1279 step 5d).

use exact_service_secrets::native::SecretError;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_128_GCM};
use sha2::{Digest, Sha256};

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
