//! Shared TCG TPM 2.0 wire-protocol helpers for non-exportable NIST P-256 hardware keys
//! shared by Linux (`tss2` TCTI) and Windows (`tbs.dll` over PCP SRK `0x81000001`, LLP 1279 step 5d).

use super::crypto_util::ecdsa_rs_to_der;
use exact_service_secrets::native::SecretError;

const TPM_ST_NO_SESSIONS: u16 = 0x8001;
const TPM_ST_SESSIONS: u16 = 0x8002;
const TPM_ST_HASHCHECK: u16 = 0x8024;
#[cfg(target_os = "linux")]
const TPM_CC_CREATE_PRIMARY: u32 = 0x0000_0131;
const TPM_CC_CREATE: u32 = 0x0000_0153;
const TPM_CC_ECDH_ZGEN: u32 = 0x0000_0154;
const TPM_CC_LOAD: u32 = 0x0000_0157;
const TPM_CC_SIGN: u32 = 0x0000_015D;
const TPM_CC_FLUSH_CONTEXT: u32 = 0x0000_0165;
#[cfg(target_os = "linux")]
const TPM_RH_OWNER: u32 = 0x4000_0001;
const TPM_RH_NULL: u32 = 0x4000_0007;
const TPM_RS_PW: u32 = 0x4000_0009;
#[cfg(windows)]
pub(super) const WINDOWS_PCP_SRK_HANDLE: u32 = 0x8100_0001;
#[cfg(target_os = "linux")]
const TPM_ALG_AES: u16 = 0x0006;
const TPM_ALG_SHA256: u16 = 0x000B;
const TPM_ALG_NULL: u16 = 0x0010;
const TPM_ALG_ECDSA: u16 = 0x0018;
const TPM_ALG_ECC: u16 = 0x0023;
#[cfg(target_os = "linux")]
const TPM_ALG_CFB: u16 = 0x0043;
const TPM_ECC_NIST_P256: u16 = 0x0003;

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
    let rc = u32::from_be_bytes([buf[6], buf[7], buf[8], buf[9]]);
    if rc != 0 {
        return Err(SecretError::new(
            "E_CRYPTO",
            format!("TPM2 command failed: rc=0x{rc:08x}"),
        ));
    }
    Ok(())
}

fn push_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_be_bytes());
}
fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_be_bytes());
}
fn push_tpm2b(b: &mut Vec<u8>, data: &[u8]) {
    push_u16(b, data.len() as u16);
    b.extend_from_slice(data);
}

fn start_cmd(tag: u16, cc: u32, handle: u32, pw: bool) -> Vec<u8> {
    let mut cmd = Vec::with_capacity(128);
    push_u16(&mut cmd, tag);
    push_u32(&mut cmd, 0);
    push_u32(&mut cmd, cc);
    push_u32(&mut cmd, handle);
    if pw {
        push_u32(&mut cmd, 9);
        push_u32(&mut cmd, TPM_RS_PW);
        cmd.extend_from_slice(&[0, 0, 0, 0, 0]);
    }
    cmd
}

fn finish_and_send(tx: &impl Tpm2Transport, mut cmd: Vec<u8>) -> Result<Vec<u8>, SecretError> {
    let len = cmd.len() as u32;
    cmd[2..6].copy_from_slice(&len.to_be_bytes());
    tx.transact(&cmd)
}

fn build_create_ecc_cmd(cc: u32, parent: u32, attrs: u32, sym: &[u16]) -> Vec<u8> {
    let mut cmd = start_cmd(TPM_ST_SESSIONS, cc, parent, true);
    cmd.extend_from_slice(&[0, 4, 0, 0, 0, 0]); // inSensitive
    let mut pub_area = Vec::with_capacity(64);
    push_u16(&mut pub_area, TPM_ALG_ECC);
    push_u16(&mut pub_area, TPM_ALG_SHA256);
    push_u32(&mut pub_area, attrs);
    push_u16(&mut pub_area, 0); // authPolicy
    for &w in sym {
        push_u16(&mut pub_area, w);
    }
    for w in [TPM_ALG_NULL, TPM_ECC_NIST_P256, TPM_ALG_NULL, 0, 0] {
        push_u16(&mut pub_area, w);
    }
    push_tpm2b(&mut cmd, &pub_area);
    push_u16(&mut cmd, 0); // outsideInfo
    push_u32(&mut cmd, 0); // creationPCR count
    cmd
}

pub(super) fn flush_context(tx: &impl Tpm2Transport, handle: u32) {
    let _ = finish_and_send(
        tx,
        start_cmd(TPM_ST_NO_SESSIONS, TPM_CC_FLUSH_CONTEXT, handle, false),
    );
}

#[cfg(target_os = "linux")]
pub(super) fn create_primary(tx: &impl Tpm2Transport) -> Result<u32, SecretError> {
    let cmd = build_create_ecc_cmd(
        TPM_CC_CREATE_PRIMARY,
        TPM_RH_OWNER,
        0x0003_0072,
        &[TPM_ALG_AES, 128, TPM_ALG_CFB],
    );
    let resp = finish_and_send(tx, cmd)?;
    read_u32(&resp, &mut 10usize)
}

pub(super) fn create_child_p256(
    tx: &impl Tpm2Transport,
    parent: u32,
) -> Result<(Vec<u8>, Vec<u8>), SecretError> {
    let cmd = build_create_ecc_cmd(TPM_CC_CREATE, parent, 0x0006_0072, &[TPM_ALG_NULL]);
    let resp = finish_and_send(tx, cmd)?;
    let mut cur = 14usize;
    let priv_b = read_tpm2b_with_len(&resp, &mut cur)?.to_vec();
    let pub_b = read_tpm2b_with_len(&resp, &mut cur)?.to_vec();
    Ok((priv_b, pub_b))
}

pub(super) fn load_child(
    tx: &impl Tpm2Transport,
    parent: u32,
    priv_blob: &[u8],
    pub_blob: &[u8],
) -> Result<u32, SecretError> {
    let mut cmd = start_cmd(TPM_ST_SESSIONS, TPM_CC_LOAD, parent, true);
    cmd.extend_from_slice(priv_blob);
    cmd.extend_from_slice(pub_blob);
    let resp = finish_and_send(tx, cmd)?;
    read_u32(&resp, &mut 10usize)
}

pub(super) fn sign_sha256(
    tx: &impl Tpm2Transport,
    key: u32,
    digest: &[u8; 32],
) -> Result<Vec<u8>, SecretError> {
    let mut cmd = start_cmd(TPM_ST_SESSIONS, TPM_CC_SIGN, key, true);
    push_tpm2b(&mut cmd, digest);
    for w in [TPM_ALG_ECDSA, TPM_ALG_SHA256, TPM_ST_HASHCHECK] {
        push_u16(&mut cmd, w);
    }
    push_u32(&mut cmd, TPM_RH_NULL);
    push_u16(&mut cmd, 0);
    let resp = finish_and_send(tx, cmd)?;
    let mut cur = 14usize;
    let sig_alg = read_u16(&resp, &mut cur)?;
    let _ = read_u16(&resp, &mut cur)?;
    if sig_alg != TPM_ALG_ECDSA {
        return Err(SecretError::new(
            "E_CRYPTO",
            format!("unexpected TPM2 signature alg 0x{sig_alg:04x}"),
        ));
    }
    let (r, s) = (
        read_tpm2b_body(&resp, &mut cur)?,
        read_tpm2b_body(&resp, &mut cur)?,
    );
    Ok(ecdsa_rs_to_der(r, s))
}

pub(super) fn ecdh_zgen(
    tx: &impl Tpm2Transport,
    key: u32,
    x: &[u8],
    y: &[u8],
) -> Result<Vec<u8>, SecretError> {
    let mut cmd = start_cmd(TPM_ST_SESSIONS, TPM_CC_ECDH_ZGEN, key, true);
    let mut pt = Vec::with_capacity(4 + x.len() + y.len());
    push_tpm2b(&mut pt, x);
    push_tpm2b(&mut pt, y);
    push_tpm2b(&mut cmd, &pt);
    let resp = finish_and_send(tx, cmd)?;
    let out_point = read_tpm2b_body(&resp, &mut 14usize)?;
    let zx = read_tpm2b_body(out_point, &mut 0usize)?;
    if zx.len() > 32 {
        return Err(SecretError::new(
            "E_CRYPTO",
            "TPM2_ECDH_ZGen returned oversized coordinate",
        ));
    }
    let mut out = vec![0u8; 32];
    out[32 - zx.len()..].copy_from_slice(zx);
    Ok(out)
}

pub(crate) fn extract_p256_public_from_tpm2b(pub_blob: &[u8]) -> Result<Vec<u8>, SecretError> {
    let body = read_tpm2b_body(pub_blob, &mut 0usize)?;
    let mut b = 0usize;
    if read_u16(body, &mut b)? != TPM_ALG_ECC {
        return Err(SecretError::new("E_CRYPTO", "TPM2 public blob is not ECC"));
    }
    let _ = (
        read_u16(body, &mut b)?,
        read_u32(body, &mut b)?,
        read_tpm2b_body(body, &mut b)?,
    );
    if read_u16(body, &mut b)? != TPM_ALG_NULL {
        let _ = (read_u16(body, &mut b)?, read_u16(body, &mut b)?);
    }
    if read_u16(body, &mut b)? != TPM_ALG_NULL {
        let _ = read_u16(body, &mut b)?;
    }
    let _ = read_u16(body, &mut b)?; // curve
    if read_u16(body, &mut b)? != TPM_ALG_NULL {
        let _ = read_u16(body, &mut b)?;
    }
    let (x, y) = (
        read_tpm2b_body(body, &mut b)?,
        read_tpm2b_body(body, &mut b)?,
    );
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

fn read_u16(buf: &[u8], cur: &mut usize) -> Result<u16, SecretError> {
    let s = buf
        .get(*cur..*cur + 2)
        .ok_or_else(|| SecretError::new("E_CRYPTO", "unexpected EOF in TPM2 response"))?;
    *cur += 2;
    Ok(u16::from_be_bytes([s[0], s[1]]))
}

fn read_u32(buf: &[u8], cur: &mut usize) -> Result<u32, SecretError> {
    let s = buf
        .get(*cur..*cur + 4)
        .ok_or_else(|| SecretError::new("E_CRYPTO", "unexpected EOF in TPM2 response"))?;
    *cur += 4;
    Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_tpm2b_body<'a>(buf: &'a [u8], cur: &mut usize) -> Result<&'a [u8], SecretError> {
    let n = usize::from(read_u16(buf, cur)?);
    let s = buf
        .get(*cur..*cur + n)
        .ok_or_else(|| SecretError::new("E_CRYPTO", "truncated TPM2B buffer"))?;
    *cur += n;
    Ok(s)
}

fn read_tpm2b_with_len<'a>(buf: &'a [u8], cur: &mut usize) -> Result<&'a [u8], SecretError> {
    let start = *cur;
    let _ = read_tpm2b_body(buf, cur)?;
    Ok(&buf[start..*cur])
}
