//! Decodes a model's pictures. Colour is resampled and filtered in linear light.

use crate::ktx2::{self, Texture};
use crate::{png, Fault, Seeds};
use exact_game_asset::model_picture::{Encoding, CLASSES, USUAL};
use exact_game_core::math;

pub(crate) const JPEG_SIGNATURE: [u8; 2] = [0xff, 0xd8];

/// The most scans a JPEG may hold. Each may visit every pixel again, whatever
/// its bytes, and an encoder writes about ten.
const SCANS: usize = 256;

/// What a picture's header states, before a pixel is held.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Header {
    pub size: [u32; 2],
    /// The most bytes decoding holds at once, beside the file.
    pub decoding: u64,
}

/// Decodes a PNG, JPEG or KTX2 and resamples its complete RGBA8 mip chain (exact IEEE `f32`,
/// no FMA, `exact_game_core::math::powf`) so multiple encodings share one decode.
///
/// A picture with a side past `largest`, a class, is refused.
pub fn build_rgba_chain(
    bytes: &[u8],
    srgb: bool,
    largest: u32,
    seeds: Seeds,
) -> Result<(u32, Vec<u8>), Fault> {
    let (size, level, linear) = first_level(bytes, srgb, largest, seeds)?;
    Ok((size, chain(level, size, &linear)))
}

/// [`build_rgba_chain`] for a picture of any side, kept at `size`, a class. The
/// KTX2 reader is linked only where `KTX2` is true.
pub(crate) fn chain_at<const KTX2: bool>(
    bytes: &[u8],
    srgb: bool,
    size: u32,
) -> Result<Vec<u8>, Fault> {
    let image = decode::<KTX2>(bytes, size, Seeds::default())?;
    let linear = linear(srgb);
    Ok(chain(level(image, size, &linear), size, &linear))
}

fn chain(mut all: Vec<u8>, size: u32, linear: &[f32; 256]) -> Vec<u8> {
    all.reserve_exact(Encoding::Rgba8.chain_bytes(size) - all.len());
    let mut start = 0;
    let mut side = size;
    while side > 1 {
        let next = resample(&all[start..], [side; 2], [side / 2; 2], linear);
        start = all.len();
        all.extend(next);
        side /= 2;
    }
    all
}

pub fn picture_fault(why: String) -> Fault {
    Fault::new(
        "A-model-picture",
        why,
        "export a PNG or an embedded JPEG of at most 1024 pixels on either side",
    )
}

/// The smallest class that holds a picture, if one does.
pub(crate) fn class([width, height]: [u32; 2]) -> Option<u32> {
    CLASSES.into_iter().find(|n| width.max(height) <= *n)
}

fn size_class(size: [u32; 2], largest: u32) -> Result<u32, Fault> {
    class(size).filter(|n| *n <= largest).ok_or_else(|| {
        let [width, height] = size;
        let mut fault = picture_fault(format!(
            "picture exceeds the largest size class: {width} by {height} pixels, and {largest} a side is the most"
        ));
        if largest == USUAL {
            fault.fix += ", or write `picture-side 2048` in the `.import` file of the model or picture";
        } else {
            fault.fix = format!("export it at no more than {largest} pixels on either side");
        }
        fault
    })
}

type Jpeg<'a> = zune_jpeg::JpegDecoder<zune_jpeg::zune_core::bytestream::ZCursor<&'a [u8]>>;

/// A JPEG's decoder with its header read.
fn jpeg(bytes: &[u8]) -> Result<(Jpeg<'_>, Header), Fault> {
    use zune_jpeg::zune_core::{
        bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions,
    };
    // The decoder can recover a partial frame even in strict mode.
    if !bytes.ends_with(&[0xff, 0xd9]) {
        return Err(picture_fault("JPEG is missing its end marker".into()));
    }
    // Coded data never holds these two bytes, so every scan is counted.
    if bytes.windows(2).filter(|w| *w == [0xff, 0xda]).count() > SCANS {
        return Err(picture_fault(format!("JPEG has more than {SCANS} scans")));
    }
    let side = usize::from(u16::MAX);
    let options = DecoderOptions::default()
        .set_max_width(side)
        .set_max_height(side)
        .set_strict_mode(true)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder
        .decode_headers()
        .map_err(|_| picture_fault("expected a JPEG header".into()))?;
    let (w, h) = decoder
        .dimensions()
        .ok_or_else(|| picture_fault("missing JPEG dimensions".into()))?;
    if w == 0 || h == 0 {
        return Err(picture_fault("JPEG has a zero width or height".into()));
    }
    // Four bytes a pixel, and two for each coefficient of at most four channels
    // that a progressive file keeps until its last scan, in whole blocks.
    let blocks = |n: usize| (n as u64).next_multiple_of(32);
    let decoding = blocks(w) * blocks(h) * 12 + (1 << 20);
    let size = [w as u32, h as u32];
    Ok((decoder, Header { size, decoding }))
}

fn texture(bytes: &[u8]) -> Result<Texture<'_>, Fault> {
    Texture::read(bytes).map_err(ktx2::fault)
}

/// Reads a picture's header.
pub(crate) fn header<const KTX2: bool>(
    bytes: &[u8],
    seeds: Seeds,
) -> Result<Header, Fault> {
    if bytes.starts_with(&ktx2::SIGNATURE) {
        if !KTX2 {
            return Err(Fault::new(
                "A-model-picture",
                "the picture is KTX2, which `convert` does not read".into(),
                "call `convert_with_ktx2`, or embed the picture as PNG or JPEG",
            ));
        }
        let texture = texture(bytes)?;
        let (size, decoding) = (texture.size, texture.decoding(0));
        return Ok(Header { size, decoding });
    }
    if bytes.starts_with(&JPEG_SIGNATURE) {
        return jpeg(bytes).map(|(_, header)| header);
    }
    let (size, decoding) = png::measure(bytes, seeds).map_err(picture_fault)?;
    Ok(Header { size, decoding })
}

/// What decoding a picture to be kept at `side` holds. A KTX2 has its own mips,
/// so a level near that side is decoded.
pub(crate) fn decoding<const KTX2: bool>(
    bytes: &[u8],
    header: &Header,
    side: u32,
) -> Result<u64, Fault> {
    if KTX2 && bytes.starts_with(&ktx2::SIGNATURE) {
        let texture = texture(bytes)?;
        return Ok(texture.decoding(texture.level_for(side)));
    }
    Ok(header.decoding)
}

fn decode<const KTX2: bool>(
    bytes: &[u8],
    side: u32,
    seeds: Seeds,
) -> Result<png::Image, Fault> {
    if KTX2 && bytes.starts_with(&ktx2::SIGNATURE) {
        let texture = texture(bytes)?;
        let image = texture.decode(texture.level_for(side));
        return image.map_err(ktx2::fault);
    }
    if !bytes.starts_with(&JPEG_SIGNATURE) {
        return png::decode(bytes, seeds).map_err(picture_fault);
    }
    let (mut decoder, header) = jpeg(bytes)?;
    let [width, height] = header.size;
    let rgba = decoder
        .decode()
        .map_err(|_| picture_fault("invalid JPEG data".into()))?;
    if rgba.len() != width as usize * height as usize * 4 {
        return Err(picture_fault("invalid JPEG pixel count".into()));
    }
    Ok(png::Image {
        width,
        height,
        rgba,
    })
}

pub fn first_level(
    bytes: &[u8],
    srgb: bool,
    largest: u32,
    seeds: Seeds,
) -> Result<(u32, Vec<u8>, [f32; 256]), Fault> {
    let size = size_class(header::<true>(bytes, seeds)?.size, largest)?;
    let image = decode::<true>(bytes, size, seeds)?;
    let linear = linear(srgb);
    Ok((size, level(image, size, &linear), linear))
}

/// The linear value of each stored byte.
fn linear(srgb: bool) -> [f32; 256] {
    std::array::from_fn(|i| {
        let s = i as f32 / 255.0;
        if !srgb {
            s
        } else if s <= 0.04045 {
            s / 12.92
        } else {
            math::powf((s + 0.055) / 1.055, 2.4)
        }
    })
}

/// The picture on a square of `size`. A side at least twice that is halved
/// first, since the filter reads only the four nearest texels.
fn level(image: png::Image, size: u32, linear: &[f32; 256]) -> Vec<u8> {
    let (mut side, mut pixels) = ([image.width, image.height], image.rgba);
    while side.iter().any(|n| *n >= size * 2) {
        let next = side.map(|n| if n >= size * 2 { n / 2 } else { n });
        pixels = resample(&pixels, side, next, linear);
        side = next;
    }
    if side == [size; 2] {
        pixels
    } else {
        resample(&pixels, side, [size; 2], linear)
    }
}

pub fn resample(pixels: &[u8], source: [u32; 2], size: [u32; 2], linear: &[f32; 256]) -> Vec<u8> {
    let encode = |f: f32| {
        let hi = linear.partition_point(|v| *v < f).clamp(1, 255);
        if f - linear[hi - 1] < linear[hi] - f {
            (hi - 1) as u8
        } else {
            hi as u8
        }
    };
    let axis = |extent: u32, size: u32| {
        (0..size).map(move |i| {
            let at = (i as f32 + 0.5) * extent as f32 / size as f32 - 0.5;
            let base = math::floor(at) as i32;
            let f = at - base as f32;
            let index = |x: i32| x.clamp(0, extent as i32 - 1) as usize;
            [(index(base), 1.0 - f), (index(base + 1), f)]
        })
    };
    let columns: Vec<_> = axis(source[0], size[0]).collect();
    let mut out = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
    for rows in axis(source[1], size[1]) {
        for &column in &columns {
            let mut value = [0.0f32; 4];
            for (y, wy) in rows {
                for (x, wx) in column {
                    let p = &pixels[(y * source[0] as usize + x) * 4..][..4];
                    let weight = wx * wy;
                    for k in 0..3 {
                        value[k] += weight * linear[p[k] as usize];
                    }
                    value[3] += weight * (p[3] as f32 / 255.0);
                }
            }
            out.extend(value[..3].iter().map(|v| encode(*v)));
            out.push((value[3] * 255.0 + 0.5) as u8);
        }
    }
    out
}
