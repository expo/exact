//! The PNG of a picture that the app copies.
use super::jpeg_picture;
use image::{
    codecs::{jpeg::JpegDecoder, webp::WebPDecoder},
    DynamicImage, ImageDecoder, ImageFormat,
};
use std::{borrow::Cow, io::Cursor};

const MAX_PIXELS: u64 = 64_000_000;
const INVALID: &str = "INVALID_IMAGE";
const LARGE: &str = "PAYLOAD_TOO_LARGE";

/// Returns a PNG as it is, with its metadata. The caller strips that.
pub fn copied_png(bytes: &[u8]) -> Result<Cow<'_, [u8]>, &'static str> {
    match image::guess_format(bytes).map_err(|_| INVALID)? {
        ImageFormat::Png => {
            let reader = png::Decoder::new(Cursor::new(bytes)).read_info();
            check(reader.map_err(|_| INVALID)?.info().size())?;
            Ok(bytes.into())
        }
        ImageFormat::Jpeg => {
            let picture = Cursor::new(jpeg_picture(bytes).ok_or(INVALID)?);
            encoded(JpegDecoder::new(picture).map_err(|_| INVALID)?)
        }
        ImageFormat::WebP => encoded(WebPDecoder::new(Cursor::new(bytes)).map_err(|_| INVALID)?),
        _ => Err(INVALID),
    }
}

fn check((width, height): (u32, u32)) -> Result<(), &'static str> {
    match u64::from(width) * u64::from(height) {
        0 => Err(INVALID),
        1..=MAX_PIXELS => Ok(()),
        _ => Err(LARGE),
    }
}

/// Turns the picture as its EXIF orientation says, because the PNG holds only pixels.
fn encoded(mut decoder: impl ImageDecoder) -> Result<Cow<'static, [u8]>, &'static str> {
    check(decoder.dimensions())?;
    let turn = decoder.orientation().map_err(|_| INVALID)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
    picture.apply_orientation(turn);
    let (width, height) = (picture.width(), picture.height());
    let (color, pixels) = if picture.color().has_alpha() {
        (png::ColorType::Rgba, picture.into_rgba8().into_raw())
    } else {
        (png::ColorType::Rgb, picture.into_rgb8().into_raw())
    };
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(color);
    encoder.set_compression(png::Compression::Fast);
    let written = encoder
        .write_header()
        .and_then(|mut png| png.write_image_data(&pixels));
    written.map_err(|_| INVALID)?;
    Ok(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::webp::WebPEncoder, ExtendedColorType::Rgba8};

    #[test]
    fn a_webp_keeps_its_transparency() {
        let pixels = [255, 0, 0, 255, 0, 255, 0, 128];
        let mut webp = Vec::new();
        WebPEncoder::new_lossless(&mut webp)
            .encode(&pixels, 2, 1, Rgba8)
            .unwrap();
        let png = copied_png(&webp).unwrap();
        let mut png = png::Decoder::new(Cursor::new(&*png)).read_info().unwrap();
        assert_eq!(png.info().size(), (2, 1));
        let mut copied = [0; 8];
        png.next_frame(&mut copied).unwrap();
        assert_eq!(copied, pixels);
    }

    #[test]
    fn a_picture_has_at_most_64_million_pixels() {
        for (size, checked) in [
            ((8000, 8000), Ok(())),
            ((8000, 8001), Err(LARGE)),
            ((u32::MAX, u32::MAX), Err(LARGE)),
            ((0, 1), Err(INVALID)),
        ] {
            assert_eq!(check(size), checked, "{size:?}");
        }
        assert_eq!(copied_png(b"GIF89a"), Err(INVALID));
    }
}
