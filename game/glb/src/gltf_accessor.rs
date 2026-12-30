//! Accessor bounds are established before a vertex or index is read.

use crate::gltf_json::{Json, Located, Result, Within};

fn word(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().expect("checked word"))
}

/// The declaration and the binary buffer of a GLB. The parsed declaration holds
/// at most `room` bytes.
pub(crate) fn chunks(bytes: &[u8], room: usize) -> Located<(Json, &[u8])> {
    if bytes.len() < 20 || bytes.len() > 128 << 20 {
        return Err("GLB length outside 20 bytes to 128 MiB".into());
    }
    if &bytes[..4] != b"glTF" || word(&bytes[4..]) != 2 {
        return Err("expected binary glTF version 2".into());
    }
    if word(&bytes[8..]) as usize != bytes.len() {
        return Err("GLB declared length differs from its bytes".into());
    }
    let (mut at, mut json, mut bin) = (12, None, None);
    while at < bytes.len() {
        let header = bytes.get(at..at + 8).ok_or("truncated chunk header")?;
        let size = word(header) as usize;
        if !size.is_multiple_of(4) {
            return Err("chunk length is not aligned".into());
        }
        at += 8;
        let end = at.checked_add(size).ok_or("chunk length overflow")?;
        let chunk = bytes.get(at..end).ok_or("truncated chunk")?;
        match &header[4..8] {
            b"JSON" if json.is_none() && at == 20 => {
                json = Some(crate::gltf_json::parse_within(chunk, room)?)
            }
            b"BIN\0" if json.is_some() && bin.is_none() => bin = Some(chunk),
            b"JSON" | b"BIN\0" => return Err("duplicate or misplaced chunk".into()),
            _ if json.is_none() => return Err("JSON must be the first chunk".into()),
            _ => (),
        }
        at = end;
    }
    let json = json.ok_or("missing JSON chunk")?;
    let bin = bin.ok_or("missing binary chunk")?;
    let buffers = json.get("buffers").list().within("buffers")?;
    if buffers.len() != 1 || !buffers[0].get("uri").absent() {
        return Err("export one embedded binary buffer".into());
    }
    let length = (buffers[0].get("byteLength").index()).within("buffers[0].byteLength")?;
    if length > bin.len() || bin.len() - length > 3 {
        return Err("buffer length differs from binary chunk".into());
    }
    Ok((json, &bin[..length]))
}

#[derive(Clone, Copy)]
struct Source<'a> {
    bytes: &'a [u8],
    stride: usize,
}

pub(crate) fn view(v: &Json, bin: &[u8]) -> Located<(std::ops::Range<usize>, usize)> {
    if v.get("buffer").index().within("buffer")? != 0 {
        return Err("buffer view names another buffer".into());
    }
    let at = v.get("byteOffset").index_or(0).within("byteOffset")?;
    let n = v.get("byteLength").index().within("byteLength")?;
    let end = at.checked_add(n).ok_or("buffer view overflow")?;
    let stride = v.get("byteStride").index_or(0).within("byteStride")?;
    if stride != 0 && (!(4..=252).contains(&stride) || !stride.is_multiple_of(4)) {
        return Err("invalid byte stride".into());
    }
    if end > bin.len() {
        return Err("buffer view past buffer".into());
    }
    Ok((at..end, stride))
}

fn source<'a>(
    json: &Json,
    bin: &'a [u8],
    item: &Json,
    count: usize,
    size: usize,
    width: usize,
    packed: bool,
) -> Located<Source<'a>> {
    let index = item.get("bufferView").index().within("bufferView")?;
    let (range, declared) = (json.get("bufferViews").at(index).map_err(Into::into))
        .and_then(|v| view(v, bin))
        .within(format_args!("bufferViews[{index}]"))?;
    let bytes = &bin[range];
    if packed && declared != 0 {
        return Err("sparse data cannot be interleaved".into());
    }
    let stride = if declared == 0 { size } else { declared };
    let offset = (item.get("byteOffset").index_or(0)).within("byteOffset")?;
    if stride < size || !offset.is_multiple_of(width) || !stride.is_multiple_of(width) {
        return Err("misaligned accessor".into());
    }
    let span = (count - 1)
        .checked_mul(stride)
        .and_then(|n| n.checked_add(size))
        .ok_or("accessor span overflow")?;
    let end = offset.checked_add(span).ok_or("accessor offset overflow")?;
    Ok(Source {
        bytes: bytes.get(offset..end).ok_or("accessor past its view")?,
        stride,
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Accessor<'a> {
    base: Option<Source<'a>>,
    sparse: Option<(Source<'a>, Source<'a>, usize, usize)>,
    pub count: usize,
    pub components: usize,
    pub kind: usize,
    pub normalized: bool,
    width: usize,
}

impl<'a> Accessor<'a> {
    pub fn read(json: &Json, bin: &'a [u8], i: usize) -> Located<Self> {
        (json.get("accessors").at(i).map_err(Into::into))
            .and_then(|a| Self::of(json, bin, a))
            .within(format_args!("accessors[{i}]"))
    }
    fn of(json: &Json, bin: &'a [u8], a: &Json) -> Located<Self> {
        let count = a.get("count").index().within("count")?;
        if count == 0 || count > (128 << 20) / 4 {
            return Err("accessor count outside its bound".into());
        }
        let kind = a.get("componentType").index().within("componentType")?;
        let width = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("unknown accessor component type".into()),
        };
        let components = match a.get("type").text().within("type")? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" if kind == 5126 => 16,
            _ => return Err("attribute is not a scalar or vector".into()),
        };
        let normalized = a.get("normalized").flag().within("normalized")?;
        if normalized && (kind == 5125 || kind == 5126) {
            return Err("invalid normalized component type".into());
        }
        let size = width * components;
        let base = if a.get("bufferView").absent() {
            None
        } else {
            Some(source(json, bin, a, count, size, width, false)?)
        };
        let s = a.get("sparse");
        let sparse = if s.absent() {
            None
        } else {
            let n = s.get("count").index().within("sparse.count")?;
            if n == 0 || n > count {
                return Err("sparse count past accessor".into());
            }
            let indices = s.get("indices");
            let w = match (indices.get("componentType").index())
                .within("sparse.indices.componentType")?
            {
                5121 => 1,
                5123 => 2,
                5125 => 4,
                _ => return Err("invalid sparse index component".into()),
            };
            let indices = source(json, bin, indices, n, w, w, true).within("sparse.indices")?;
            let values = (source(json, bin, s.get("values"), n, size, width, true))
                .within("sparse.values")?;
            let mut previous = None;
            for i in 0..n {
                let index = unsigned(&indices.bytes[i * w..], w) as usize;
                if index >= count || previous.is_some_and(|p| p >= index) {
                    return Err("sparse indices must be ordered within accessor".into());
                }
                previous = Some(index);
            }
            Some((indices, values, n, w))
        };
        Ok(Self {
            base,
            sparse,
            count,
            components,
            kind,
            normalized,
            width,
        })
    }
    fn row(&self, index: usize) -> Option<&'a [u8]> {
        if let Some((indices, values, n, w)) = self.sparse {
            let (mut lo, mut hi) = (0, n);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                match (unsigned(&indices.bytes[mid * w..], w) as usize).cmp(&index) {
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                    std::cmp::Ordering::Equal => return Some(&values.bytes[mid * values.stride..]),
                }
            }
        }
        self.base.map(|b| &b.bytes[index * b.stride..])
    }
    pub fn index(&self, i: usize) -> u32 {
        self.row(i).map_or(0, |b| unsigned(b, self.width))
    }
    pub fn vector(&self, i: usize) -> Result<[f32; 4]> {
        if self.components > 4 {
            return Err("expected a vector accessor");
        }
        let mut out = [0.0, 0.0, 0.0, 1.0];
        for (j, v) in out.iter_mut().enumerate().take(self.components) {
            *v = self.component(i, j)?;
        }
        Ok(out)
    }
    pub fn component(&self, i: usize, j: usize) -> Result<f32> {
        if i >= self.count || j >= self.components {
            return Err("accessor index out of range");
        }
        let v = self.row(i).map_or(0.0, |b| {
            let b = &b[j * self.width..];
            if self.kind == 5126 {
                f32::from_bits(word(b))
            } else if self.kind == 5120 || self.kind == 5122 {
                let signed = if self.kind == 5120 {
                    i32::from(b[0] as i8)
                } else {
                    i32::from(i16::from_le_bytes([b[0], b[1]]))
                };
                if self.normalized {
                    (signed as f32 / ((1u32 << (self.width * 8 - 1)) - 1) as f32).max(-1.0)
                } else {
                    signed as f32
                }
            } else {
                unsigned(b, self.width) as f32
                    / if self.normalized {
                        ((1u64 << (self.width * 8)) - 1) as f32
                    } else {
                        1.0
                    }
            }
        });
        if !v.is_finite() {
            return Err("non-finite attribute");
        }
        Ok(v)
    }
}

fn unsigned(b: &[u8], width: usize) -> u32 {
    match width {
        1 => b[0] as u32,
        2 => u16::from_le_bytes([b[0], b[1]]) as u32,
        _ => word(b),
    }
}
