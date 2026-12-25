//! HEIC and AVIF stills. A host decodes them with what is installed on the computer.
use super::images::own_dimensions;

/// The longer side of a packaged photo once it is decoded.
pub const PACKAGED_EDGE: u16 = 2048;

/// The `ftyp` box names the brand at byte eight. A JPEG segment can hold the
/// same bytes, so refuse its marker.
pub fn heif(bytes: &[u8]) -> bool {
    !bytes.starts_with(&[0xff, 0xd8])
        && matches!(
            bytes.get(4..12),
            Some(b"ftypheic" | b"ftypheix" | b"ftypmif1" | b"ftypavif")
        )
}

pub(super) fn named(source: &str) -> bool {
    [".heic", ".heif", ".avif"]
        .iter()
        .any(|end| source.ends_with(end))
}

/// The largest size that the file declares, without decoding it. Every `ispe` box
/// (ISO/IEC 23008-12, 6.5.3) must be within the limits: one describes the photo and
/// the others its tiles and thumbnails.
pub fn heif_size(bytes: &[u8]) -> Result<(u32, u32), String> {
    if !heif(bytes) {
        return Err("expected a HEIC or AVIF still".into());
    }
    let mut largest = None;
    for size in bytes
        .windows(20)
        .filter(|b| b.starts_with(b"\0\0\0\x14ispe"))
    {
        let side = |at: usize| u32::from_be_bytes(size[at..at + 4].try_into().unwrap());
        let (w, h) = (side(12), side(16));
        own_dimensions(w, h)?;
        largest = largest.max(Some((w * h, w, h)));
    }
    let (_, w, h) = largest.ok_or("the photo does not declare its size")?;
    Ok((w, h))
}

/// Bound the longer side, keeping the aspect ratio.
pub fn scaled(size: (u32, u32), limit: u16) -> (u32, u32) {
    let (limit, edge) = (u32::from(limit), size.0.max(size.1));
    if edge <= limit {
        return size;
    }
    let fit = |n: u32| ((n * limit + edge / 2) / edge).max(1);
    (fit(size.0), fit(size.1))
}
