//! The size of a picture that a source answers, read without decoding it (LLP 1162.003 D2).
use super::*;
use image::metadata::Orientation;

/// What the address of a picture that a source answered starts with.
pub const SOURCE_PICTURE: &str = "picture:";

/// The upright size of a complete picture that `own_still` can decode.
pub fn picture_size(bytes: &[u8]) -> Result<(u32, u32), String> {
    if heif::heif(bytes) {
        heif::heif_fits(bytes)?;
        let (w, h) = heif::heif_size(bytes)?;
        return Ok(if quarter_turned(bytes) {
            (h, w)
        } else {
            (w, h)
        });
    }
    let input = std::io::Cursor::new(bytes);
    match image::guess_format(bytes).ok() {
        Some(ImageFormat::Png) => {
            let reader = png_reader_of::<true>(bytes)?;
            let size = reader.info().size();
            if !ended(bytes) {
                return Err("the PNG is incomplete".into());
            }
            Ok(size)
        }
        Some(ImageFormat::Jpeg) => {
            let picture = jpeg_picture(bytes).ok_or("the JPEG is incomplete")?;
            let input = std::io::Cursor::new(picture);
            let jpeg = image::codecs::jpeg::JpegDecoder::new(input).map_err(|e| e.to_string())?;
            let (w, h) = jpeg.dimensions();
            if own_dimensions(w, h).is_ok() {
                return upright(jpeg);
            }
            // Only the decoder knows which larger files it can reduce.
            own_still(bytes, (1, 1)).map(|still| still.natural)
        }
        Some(ImageFormat::WebP)
            if bytes.len() >= 12
                && u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize
                    == bytes.len() - 8 =>
        {
            let webp = image::codecs::webp::WebPDecoder::new(input).map_err(|e| e.to_string())?;
            if webp.has_animation() {
                return Err("expected a static WebP".into());
            }
            upright(webp)
        }
        _ => Err("expected a complete PNG, JPEG, WebP, HEIC or AVIF".into()),
    }
}

fn upright(mut decoder: impl ImageDecoder) -> Result<(u32, u32), String> {
    let (w, h) = decoder.dimensions();
    own_dimensions(w, h)?;
    let turn: Orientation = decoder.orientation().map_err(|e| e.to_string())?;
    Ok(if turn.to_exif() >= 5 { (h, w) } else { (w, h) })
}

/// Whether the chunks of a PNG reach `IEND` (PNG, third edition, 5.3).
fn ended(bytes: &[u8]) -> bool {
    let mut rest = bytes.get(8..);
    while let Some((length, chunk)) = rest.and_then(|r| r.split_first_chunk::<4>()) {
        let end = u32::from_be_bytes(*length) as usize + 8;
        if chunk.len() < end {
            return false;
        }
        if chunk.starts_with(b"IEND") {
            return true;
        }
        rest = chunk.get(end..);
    }
    false
}

/// Whether the `irot` box (ISO/IEC 23008-12, 6.5.10) turns the photo onto its side.
fn quarter_turned(bytes: &[u8]) -> bool {
    let mut boxes = bytes.windows(9);
    boxes
        .find(|b| b.starts_with(b"\0\0\0\x09irot"))
        .is_some_and(|b| b[8] & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![7; (width * height * 3) as usize])
            .unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn only_a_complete_picture_has_a_size() {
        let whole = png(3, 2);
        assert_eq!(picture_size(&whole), Ok((3, 2)));
        for end in 0..whole.len() {
            assert!(picture_size(&whole[..end]).is_err(), "{end}");
        }
        let refused: [&[u8]; 3] = [b"<svg width='1' height='1'/>", b"<html>", b"{}"];
        assert!(refused.iter().all(|body| picture_size(body).is_err()));
        assert!(picture_size(&png(8193, 1)).is_err());
    }

    #[test]
    fn a_turned_photo_has_its_upright_size() {
        // One `ispe` of 4 by 3 and an `irot` of a quarter turn.
        let photo = |angle: u8| {
            let ispe = b"\0\0\0\x14ispe\0\0\0\0\0\0\0\x04\0\0\0\x03";
            let irot = [&b"\0\0\0\x09irot"[..], &[angle]].concat();
            let body = [&b"meta"[..], ispe, &irot].concat();
            let length = (body.len() as u32 + 4).to_be_bytes();
            [&b"\0\0\0\x10ftypheic\0\0\0\0"[..], &length, &body].concat()
        };
        assert_eq!(picture_size(&photo(0)), Ok((4, 3)));
        assert_eq!(picture_size(&photo(1)), Ok((3, 4)));
    }
}
