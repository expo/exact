//! Shared TCG TPM 2.0 wire-protocol helpers for non-exportable NIST P-256 hardware keys
//! (`TPM2_CreatePrimary`, `TPM2_Create`, `TPM2_Load`, `TPM2_Sign`, `TPM2_ECDH_ZGen`,
//! `TPM2_FlushContext`) shared by Linux (`tss2` TCTI) and Windows (`tbs.dll` over the
//! Platform Crypto Provider Storage Root Key `0x81000001`, LLP 1279 step 5d).

use super::crypto_util::ecdsa_rs_to_der;
use exact_service_secrets::native::SecretError;

pub(super) const TPM_ST_NO_SESSIONS: u16 = 0x8001;
pub(super) const TPM_ST_SESSIONS: u16 = 0x8002;
pub(super) const TPM_ST_HASHCHECK: u16 = 0x8024;
#[cfg(target_os = "linux")]
pub(super) const TPM_CC_CREATE_PRIMARY: u32 = 0x0000_0131;
pub(super) const TPM_CC_CREATE: u32 = 0x0000_0153;
pub(super) const TPM_CC_ECDH_ZGEN: u32 = 0x0000_0154;
pub(super) const TPM_CC_LOAD: u32 = 0x0000_0157;
pub(super) const TPM_CC_SIGN: u32 = 0x0000_015D;
pub(super) const TPM_CC_FLUSH_CONTEXT: u32 = 0x0000_0165;
#[cfg(target_os = "linux")]
pub(super) const TPM_RH_OWNER: u32 = 0x4000_0001;
pub(super) const TPM_RH_NULL: u32 = 0x4000_0007;
pub(super) const TPM_RS_PW: u32 = 0x4000_0009;
/// Windows Platform Crypto Provider persistent TPM 2.0 Storage Root Key handle.
#[cfg(windows)]
pub(super) const WINDOWS_PCP_SRK_HANDLE: u32 = 0x8100_0001;
#[cfg(target_os = "linux")]
pub(super) const TPM_ALG_AES: u16 = 0x0006;
pub(super) const TPM_ALG_SHA256: u16 = 0x000B;
pub(super) const TPM_ALG_NULL: u16 = 0x0010;
pub(super) const TPM_ALG_ECDSA: u16 = 0x0018;
pub(super) const TPM_ALG_ECC: u16 = 0x0023;
#[cfg(target_os = "linux")]
pub(super) const TPM_ALG_CFB: u16 = 0x0043;
pub(super) const TPM_ECC_NIST_P256: u16 = 0x0003;

// `TPMA_OBJECT`: fixedTPM (1<<1) | fixedParent (1<<4) | sensitiveDataOrigin (1<<5) |
// userWithAuth (1<<6) | restricted (1<<16) | decrypt (1<<17).
#[cfg(target_os = "linux")]
const PRIMARY_ATTRS: u32 = 0x0003_0072;
// Non-exportable P-256 child key supporting both ECDSA sign (1<<18) and ECDH decrypt (1<<17).
const CHILD_ATTRS: u32 = 0x0006_0072;

/// Transport for submitting raw TCG TPM 2.0 command buffers and receiving raw response buffers.
pub(super) trait Tpm2Transport {
    fn transact(&self, cmd: &[u8]) -> Result<Vec<u8>, SecretError>;
}

pub(super) fn check_tpm2_response(buf: &[u8]) -> Result<(), SecretError> {
    if buf.len() < 10 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "TPM2 returned truncated response header",
        ));
    }
    let resp_rc = u32::from_be_bytes([buf[6], buf[7], buf[8], buf[9]]);
    if resp_rc != 0 {
        return Err(SecretError::new(
            "E_CRYPTO",
            format!("TPM2 command failed: rc=0x{resp_rc:08x}"),
        ));
    }
    Ok(())
}

pub(super) fn flush_context(tx: &impl Tpm2Transport, handle: u32) {
    let mut cmd = Vec::with_capacity(14);
    push_header(&mut cmd, TPM_ST_NO_SESSIONS, TPM_CC_FLUSH_CONTEXT);
    cmd.extend_from_slice(&handle.to_be_bytes());
    finish_header(&mut cmd);
    let _ = tx.transact(&cmd);
}

#[cfg(target_os = "linux")]
pub(super) fn create_primary(tx: &impl Tpm2Transport) -> Result<u32, SecretError> {
    let mut cmd = Vec::with_capacity(128);
    push_header(&mut cmd, TPM_ST_SESSIONS, TPM_CC_CREATE_PRIMARY);
    cmd.extend_from_slice(&TPM_RH_OWNER.to_be_bytes());
    push_pw_session(&mut cmd);
    cmd.extend_from_slice(&[0x00, 0x04, 0x00, 0x00, 0x00, 0x00]); // inSensitive
    let mut pub_area = Vec::with_capacity(64);
    pub_area.extend_from_slice(&TPM_ALG_ECC.to_be_bytes());
    pub_area.extend_from_slice(&TPM_ALG_SHA256.to_be_bytes());
    pub_area.extend_from_slice(&PRIMARY_ATTRS.to_be_bytes());
    pub_area.extend_from_slice(&0u16.to_be_bytes()); // authPolicy
    pub_area.extend_from_slice(&TPM_ALG_AES.to_be_bytes());
    pub_area.extend_from_slice(&128u16.to_be_bytes());
    pub_area.extend_from_slice(&TPM_ALG_CFB.to_be_bytes());
    pub_area.extend_from_slice(&TPM_ALG_NULL.to_be_bytes()); // scheme
    pub_area.extend_from_slice(&TPM_ECC_NIST_P256.to_be_bytes());
    pub_area.extend_from_slice(&TPM_ALG_NULL.to_be_bytes()); // kdf
    pub_area.extend_from_slice(&0u16.to_be_bytes()); // unique.x
    pub_area.extend_from_slice(&0u16.to_be_bytes()); // unique.y
    push_tpm2b(&mut cmd, &pub_area);
    cmd.extend_from_slice(&0u16.to_be_bytes()); // outsideInfo
    cmd.extend_from_slice(&0u32.to_be_bytes()); // creationPCR count
    finish_header(&mut cmd);

    let resp = tx.transact(&cmd)?;
    if resp.len() < 14 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "TPM2_CreatePrimary response truncated",
        ));
    }
    Ok(u32::from_be_bytes([resp[10], resp[11], resp[12], resp[13]]))
}

pub(super) fn create_child_p256(
    tx: &impl Tpm2Transport,
    parent: u32,
) -> Result<(Vec<u8>, Vec<u8>), SecretError> {
    let mut cmd = Vec::with_capacity(128);
    push_header(&mut cmd, TPM_ST_SESSIONS, TPM_CC_CREATE);
    cmd.extend_from_slice(&parent.to_be_bytes());
    push_pw_session(&mut cmd);
    cmd.extend_from_slice(&[0x00, 0x04, 0x00, 0x00, 0x00, 0x00]); // inSensitive
    let mut pub_area = Vec::with_capacity(64);
    pub_area.extend_from_slice(&TPM_ALG_ECC.to_be_bytes());
    pub_area.extend_from_slice(&TPM_ALG_SHA256.to_be_bytes());
    pub_area.extend_from_slice(&CHILD_ATTRS.to_be_bytes());
    pub_area.extend_from_slice(&0u16.to_be_bytes()); // authPolicy
    pub_area.extend_from_slice(&TPM_ALG_NULL.to_be_bytes()); // symmetric
    pub_area.extend_from_slice(&TPM_ALG_NULL.to_be_bytes()); // scheme (allows ECDSA + ECDH)
    pub_area.extend_from_slice(&TPM_ECC_NIST_P256.to_be_bytes());
    pub_area.extend_from_slice(&TPM_ALG_NULL.to_be_bytes()); // kdf
    pub_area.extend_from_slice(&0u16.to_be_bytes()); // unique.x
    pub_area.extend_from_slice(&0u16.to_be_bytes()); // unique.y
    push_tpm2b(&mut cmd, &pub_area);
    cmd.extend_from_slice(&0u16.to_be_bytes()); // outsideInfo
    cmd.extend_from_slice(&0u32.to_be_bytes()); // creationPCR count
    finish_header(&mut cmd);

    let resp = tx.transact(&cmd)?;
    let mut cur = 14usize; // header (10) + paramSize (4)
    let out_priv = read_tpm2b_with_len(&resp, &mut cur)?;
    let out_pub = read_tpm2b_with_len(&resp, &mut cur)?;
    Ok((out_priv.to_vec(), out_pub.to_vec()))
}

pub(super) fn load_child(
    tx: &impl Tpm2Transport,
    parent: u32,
    priv_blob: &[u8],
    pub_blob: &[u8],
) -> Result<u32, SecretError> {
    let mut cmd = Vec::with_capacity(32 + priv_blob.len() + pub_blob.len());
    push_header(&mut cmd, TPM_ST_SESSIONS, TPM_CC_LOAD);
    cmd.extend_from_slice(&parent.to_be_bytes());
    push_pw_session(&mut cmd);
    cmd.extend_from_slice(priv_blob);
    cmd.extend_from_slice(pub_blob);
    finish_header(&mut cmd);

    let resp = tx.transact(&cmd)?;
    if resp.len() < 14 {
        return Err(SecretError::new("E_CRYPTO", "TPM2_Load response truncated"));
    }
    Ok(u32::from_be_bytes([resp[10], resp[11], resp[12], resp[13]]))
}

pub(super) fn sign_sha256(
    tx: &impl Tpm2Transport,
    key_handle: u32,
    digest: &[u8; 32],
) -> Result<Vec<u8>, SecretError> {
    let mut cmd = Vec::with_capacity(96);
    push_header(&mut cmd, TPM_ST_SESSIONS, TPM_CC_SIGN);
    cmd.extend_from_slice(&key_handle.to_be_bytes());
    push_pw_session(&mut cmd);
    push_tpm2b(&mut cmd, digest);
    cmd.extend_from_slice(&TPM_ALG_ECDSA.to_be_bytes());
    cmd.extend_from_slice(&TPM_ALG_SHA256.to_be_bytes());
    cmd.extend_from_slice(&TPM_ST_HASHCHECK.to_be_bytes());
    cmd.extend_from_slice(&TPM_RH_NULL.to_be_bytes());
    cmd.extend_from_slice(&0u16.to_be_bytes());
    finish_header(&mut cmd);

    let resp = tx.transact(&cmd)?;
    let mut cur = 14usize;
    let sig_alg = read_u16(&resp, &mut cur)?;
    let _hash_alg = read_u16(&resp, &mut cur)?;
    if sig_alg != TPM_ALG_ECDSA {
        return Err(SecretError::new(
            "E_CRYPTO",
            format!("unexpected TPM2 signature alg 0x{sig_alg:04x}"),
        ));
    }
    let r = read_tpm2b_body(&resp, &mut cur)?;
    let s = read_tpm2b_body(&resp, &mut cur)?;
    Ok(ecdsa_rs_to_der(r, s))
}

pub(super) fn ecdh_zgen(
    tx: &impl Tpm2Transport,
    key_handle: u32,
    x: &[u8],
    y: &[u8],
) -> Result<Vec<u8>, SecretError> {
    let mut cmd = Vec::with_capacity(128);
    push_header(&mut cmd, TPM_ST_SESSIONS, TPM_CC_ECDH_ZGEN);
    cmd.extend_from_slice(&key_handle.to_be_bytes());
    push_pw_session(&mut cmd);
    let mut point = Vec::with_capacity(2 + x.len() + 2 + y.len());
    push_tpm2b(&mut point, x);
    push_tpm2b(&mut point, y);
    push_tpm2b(&mut cmd, &point);
    finish_header(&mut cmd);

    let resp = tx.transact(&cmd)?;
    let mut cur = 14usize;
    let out_point = read_tpm2b_body(&resp, &mut cur)?;
    let mut pcur = 0usize;
    let zx = read_tpm2b_body(out_point, &mut pcur)?;
    let mut out = vec![0u8; 32];
    if zx.len() > 32 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "TPM2_ECDH_ZGen returned oversized coordinate",
        ));
    }
    out[32 - zx.len()..].copy_from_slice(zx);
    Ok(out)
}

/// Parses the 65-byte uncompressed X9.63 public key (`0x04 || X(32) || Y(32)`) from a marshaled
/// `TPM2B_PUBLIC` ECC P-256 blob.
pub(crate) fn extract_p256_public_from_tpm2b(pub_blob: &[u8]) -> Result<Vec<u8>, SecretError> {
    let mut cur = 0usize;
    let body = read_tpm2b_body(pub_blob, &mut cur)?;
    let mut b = 0usize;
    let alg = read_u16(body, &mut b)?;
    if alg != TPM_ALG_ECC {
        return Err(SecretError::new("E_CRYPTO", "TPM2 public blob is not ECC"));
    }
    let _name_alg = read_u16(body, &mut b)?;
    let _attrs = read_u32(body, &mut b)?;
    let _auth_policy = read_tpm2b_body(body, &mut b)?;
    let sym_alg = read_u16(body, &mut b)?;
    if sym_alg != TPM_ALG_NULL {
        let _key_bits = read_u16(body, &mut b)?;
        let _mode = read_u16(body, &mut b)?;
    }
    let scheme = read_u16(body, &mut b)?;
    if scheme != TPM_ALG_NULL {
        let _scheme_hash = read_u16(body, &mut b)?;
    }
    let _curve = read_u16(body, &mut b)?;
    let kdf = read_u16(body, &mut b)?;
    if kdf != TPM_ALG_NULL {
        let _kdf_hash = read_u16(body, &mut b)?;
    }
    let x = read_tpm2b_body(body, &mut b)?;
    let y = read_tpm2b_body(body, &mut b)?;
    if x.len() > 32 || y.len() > 32 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "invalid TPM2 P-256 point size",
        ));
    }
    let mut out = vec![0u8; 65];
    out[0] = 0x04;
    out[1 + (32 - x.len())..33].copy_from_slice(x);
    out[33 + (32 - y.len())..65].copy_from_slice(y);
    Ok(out)
}

fn push_header(buf: &mut Vec<u8>, tag: u16, cc: u32) {
    buf.extend_from_slice(&tag.to_be_bytes());
    buf.extend_from_slice(&0u32.to_be_bytes());
    buf.extend_from_slice(&cc.to_be_bytes());
}

fn finish_header(buf: &mut [u8]) {
    let len = buf.len() as u32;
    buf[2..6].copy_from_slice(&len.to_be_bytes());
}

fn push_pw_session(buf: &mut Vec<u8>) {
    buf.extend_from_slice(&9u32.to_be_bytes());
    buf.extend_from_slice(&TPM_RS_PW.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.push(0);
    buf.extend_from_slice(&0u16.to_be_bytes());
}

fn push_tpm2b(buf: &mut Vec<u8>, data: &[u8]) {
    buf.extend_from_slice(&(data.len() as u16).to_be_bytes());
    buf.extend_from_slice(data);
}

fn read_u16(buf: &[u8], cur: &mut usize) -> Result<u16, SecretError> {
    if buf.len().saturating_sub(*cur) < 2 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "unexpected EOF in TPM2 response",
        ));
    }
    let v = u16::from_be_bytes([buf[*cur], buf[*cur + 1]]);
    *cur += 2;
    Ok(v)
}

fn read_u32(buf: &[u8], cur: &mut usize) -> Result<u32, SecretError> {
    if buf.len().saturating_sub(*cur) < 4 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "unexpected EOF in TPM2 response",
        ));
    }
    let v = u32::from_be_bytes([buf[*cur], buf[*cur + 1], buf[*cur + 2], buf[*cur + 3]]);
    *cur += 4;
    Ok(v)
}

fn read_tpm2b_body<'a>(buf: &'a [u8], cur: &mut usize) -> Result<&'a [u8], SecretError> {
    let n = usize::from(read_u16(buf, cur)?);
    if buf.len().saturating_sub(*cur) < n {
        return Err(SecretError::new("E_CRYPTO", "truncated TPM2B buffer"));
    }
    let slice = &buf[*cur..*cur + n];
    *cur += n;
    Ok(slice)
}

fn read_tpm2b_with_len<'a>(buf: &'a [u8], cur: &mut usize) -> Result<&'a [u8], SecretError> {
    let start = *cur;
    let _ = read_tpm2b_body(buf, cur)?;
    Ok(&buf[start..*cur])
}
