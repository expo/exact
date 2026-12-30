//! Embedded text and binary glTF share the accessor reader.

use crate::gltf_json::{Json, Located, Result, Within};
use std::borrow::Cow;

pub(crate) fn read(bytes: &[u8]) -> Located<(Json, Cow<'_, [u8]>)> {
    if bytes.starts_with(b"glTF") {
        let (json, bin) = crate::gltf_accessor::chunks(bytes, usize::MAX)?;
        return Ok((json, Cow::Borrowed(bin)));
    }
    let json = crate::gltf_json::parse(bytes)?;
    let buffers = json
        .get("buffers")
        .list()
        .map_err(|_| "choose the embedded glTF export option")?;
    if buffers.len() != 1 {
        return Err("export one embedded buffer".into());
    }
    let uri = buffers[0].get("uri").text().within("buffers[0].uri")?;
    let encoded = uri
        .strip_prefix("data:application/octet-stream;base64,")
        .or_else(|| uri.strip_prefix("data:application/gltf-buffer;base64,"))
        .ok_or("export an embedded base64 buffer")?;
    if encoded.len() > (128 << 20) * 4 / 3 + 4 || !encoded.len().is_multiple_of(4) {
        return Err("invalid embedded buffer length".into());
    }
    let mut bin = Vec::with_capacity(encoded.len() / 4 * 3);
    let digit = |b| -> Result<u32> {
        match b {
            b'A'..=b'Z' => Ok((b - b'A') as u32),
            b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 buffer"),
        }
    };
    for (i, c) in encoded.as_bytes().as_chunks::<4>().0.iter().enumerate() {
        let last = (i + 1) * 4 == encoded.len();
        let pad = if c[2] == b'=' {
            2
        } else {
            usize::from(c[3] == b'=')
        };
        if pad > 0 && (!last || c[3] != b'=') {
            return Err("invalid base64 padding".into());
        }
        let a = digit(c[0])?;
        let b = digit(c[1])?;
        let c2 = if pad == 2 { 0 } else { digit(c[2])? };
        let d = if pad > 0 { 0 } else { digit(c[3])? };
        if (pad == 2 && b & 15 != 0) || (pad == 1 && c2 & 3 != 0) {
            return Err("noncanonical base64 padding".into());
        }
        let bits = (a << 18) | (b << 12) | (c2 << 6) | d;
        bin.extend(&[(bits >> 16) as u8, (bits >> 8) as u8, bits as u8][..3 - pad]);
    }
    if bin.len() != (buffers[0].get("byteLength").index()).within("buffers[0].byteLength")? {
        return Err("embedded buffer length differs from declaration".into());
    }
    Ok((json, Cow::Owned(bin)))
}
