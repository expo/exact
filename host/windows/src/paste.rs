//! Turn one clipboard offer into a picture the window can show (LLP 1271.008 D12).
use exact_linux_api::pasted::{Pasted, Picture};
use exact_pkg_clipboard::{sanitize_png, SanitizeError, MAX_CLIPBOARD_BYTES, MAX_PIXELS};
use image::{codecs::bmp::BmpDecoder, codecs::png::PngEncoder, DynamicImage, ImageDecoder};
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

pub(crate) const INVALID: &str = "INVALID_IMAGE";
pub(crate) const LARGE: &str = "PAYLOAD_TOO_LARGE";
const SAVE: &str = "SAVE_FAILED";
pub(crate) const DENIED: &str = "PermissionDenied: Paste needs the active window";
pub(crate) const UNAVAILABLE: &str = "UNAVAILABLE";

/// Windows may wait for the copying app to draw the picture. Only the caller can keep it.
pub(crate) fn within<T: Send + 'static>(
    wait: Duration,
    read: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = send.send(read());
        })
        .map_err(|_| UNAVAILABLE)?;
    receive.recv_timeout(wait).map_err(|_| UNAVAILABLE)?
}

fn bitmap(bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(bytes)).map_err(|_| INVALID)?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 {
        return Err(INVALID);
    }
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(LARGE);
    }
    let picture = DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
    let mut png = Vec::new();
    picture
        .write_with_encoder(PngEncoder::new(&mut png))
        .map_err(|_| INVALID)?;
    Ok(png)
}

pub(crate) fn paste(
    pictures: &Pasted,
    folder: &Path,
    dib: bool,
    bytes: &[u8],
    current: impl Fn() -> bool,
) -> Result<Value, &'static str> {
    if bytes.len() > MAX_CLIPBOARD_BYTES {
        return Err(LARGE);
    }
    let png = if dib {
        bitmap(bytes)?
    } else {
        sanitize_png(&exact_linux_api::copied_png(bytes)?).map_err(|e| match e {
            SanitizeError::PayloadTooLarge { .. } => LARGE,
            _ => INVALID,
        })?
    };
    if png.len() > MAX_CLIPBOARD_BYTES {
        return Err(LARGE);
    }
    let side = |at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    let mut id = [0; 16];
    getrandom::fill(&mut id).map_err(|_| SAVE)?;
    let key = format!("{:032x}", u128::from_ne_bytes(id));
    let picture = Picture::save(&png, folder, &key).map_err(|_| SAVE)?;
    if !current() {
        return Err(DENIED);
    }
    let path = pictures.keep(&key, picture).ok_or(SAVE)?;
    Ok(json!({"path": path, "type": "image/png", "width": side(16), "height": side(20)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] =
        include_bytes!("../../../modules/packages/clipboard/tests/image/assets/badge.png");
    const JPEG: &[u8] =
        include_bytes!("../../../modules/packages/clipboard/tests/image/assets/photo.jpg");

    #[test]
    fn a_late_owner_cannot_deliver_a_picture() {
        let (release, owner) = std::sync::mpsc::channel();
        let result = within(Duration::from_millis(10), move || {
            owner.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(PNG)
        });
        release.send(()).unwrap();
        assert_eq!(result, Err("UNAVAILABLE"));
        assert_eq!(within(Duration::from_secs(5), || Ok(PNG)), Ok(PNG));
    }

    #[test]
    fn a_paste_keeps_only_upright_pixels_in_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Pasted::default();
        for (bytes, width, height) in [(PNG, 2, 1), (JPEG, 16, 32)] {
            let result = paste(&pictures, dir.path(), false, bytes, || true).unwrap();
            let path = result["path"].as_str().unwrap();
            assert!(exact_linux_api::pasted::names(path));
            assert_eq!(
                result,
                json!({"path":path, "type":"image/png", "width":width, "height":height})
            );
            assert!(!Pasted::default().holds(path));
            let saved = pictures.read(path, u64::MAX).unwrap();
            let expected = exact_linux_api::copied_png(bytes).unwrap();
            assert_eq!(saved, exact_pkg_clipboard::sanitize_png(&expected).unwrap());
            assert!(!saved.windows(7).any(|s| s == b"private" || s == b"at home"));
            let pixels = exact_linux_api::png(&saved).unwrap();
            assert_eq!((pixels.width, pixels.height), (width, height));
            let rgb = &pixels.rgba;
            assert!(rgb[0] > 240 && rgb[1] < 16 && rgb[2] < 16);
            if width == 2 {
                assert_eq!(rgb[4..], [0, 255, 0, 255]);
            } else {
                assert!(rgb[rgb.len() - 2] > 240);
            }
        }
    }

    #[test]
    fn the_picture_loader_can_show_the_paste_only_in_its_window() {
        use std::sync::{mpsc, Arc};
        let dir = tempfile::tempdir().unwrap();
        let art = crate::Artwork::default();
        let result = paste(&art.pasted, dir.path(), false, PNG, || true).unwrap();
        let path = result["path"].as_str().unwrap();
        for (window, owns) in [(art, true), (crate::Artwork::default(), false)] {
            let mut window = window;
            window.folder = Some(dir.path().into());
            let (tx, rx) = mpsc::channel();
            let wake = Arc::new(move || {
                let _ = tx.send(());
            });
            let (mut ask, mut painter) = crate::artwork::pictures(
                window.into(),
                None,
                Default::default(),
                Arc::downgrade(&wake),
            );
            assert!(ask(path).is_none());
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            let outcome = painter.outcome(path).unwrap();
            if owns {
                assert_eq!(outcome.unwrap(), (2., 1.));
                assert!(ask(path).is_some());
            } else {
                assert!(outcome.is_err());
            }
        }
    }

    #[test]
    fn a_paste_checks_both_limits_and_cannot_publish_after_focus_loss() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Pasted::default();
        let read = |bytes: &[u8]| paste(&pictures, dir.path(), false, bytes, || true);
        let mut large = PNG.to_vec();
        large[16..20].copy_from_slice(&8000u32.to_be_bytes());
        large[20..24].copy_from_slice(&8001u32.to_be_bytes());
        let crc = exact_pkg_clipboard::crc32_ieee(&large[12..29]);
        large[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(read(&large), Err("PAYLOAD_TOO_LARGE"));
        assert_eq!(read(&vec![0; (64 << 20) + 1]), Err("PAYLOAD_TOO_LARGE"));
        assert_eq!(read(&PNG[..50]), Err("INVALID_IMAGE"));
        assert_eq!(
            paste(&pictures, dir.path(), false, PNG, || false),
            Err(DENIED)
        );
        let bad = dir.path().join("bad\0path");
        assert_eq!(
            paste(&pictures, &bad, false, PNG, || true),
            Err("SAVE_FAILED")
        );
    }

    #[test]
    fn a_windows_bitmap_honors_row_order_padding_and_reserved_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Pasted::default();
        for (height, depth, pixels) in [
            (-2i32, 32u16, [0, 0, 255, 0, 0, 255, 0, 0]),
            (2, 24, [0, 255, 0, 1, 0, 0, 255, 2]),
        ] {
            let mut dib = vec![0; 40];
            dib[0] = 40;
            dib[4] = 1;
            dib[8..12].copy_from_slice(&height.to_le_bytes());
            dib[12] = 1;
            dib[14..16].copy_from_slice(&depth.to_le_bytes());
            dib.extend(pixels);
            let read = |bytes: &[u8]| paste(&pictures, dir.path(), true, bytes, || true);
            let result = read(&dib).unwrap();
            let saved = pictures
                .read(result["path"].as_str().unwrap(), 1024)
                .unwrap();
            let pixels = exact_linux_api::png(&saved).unwrap();
            assert_eq!(pixels.rgba, [255, 0, 0, 255, 0, 255, 0, 255]);
            assert_eq!(read(&dib[..44]), Err("INVALID_IMAGE"));
            dib[4..8].copy_from_slice(&8000i32.to_le_bytes());
            dib[8..12].copy_from_slice(&8001i32.to_le_bytes());
            assert_eq!(read(&dib), Err("PAYLOAD_TOO_LARGE"));
            dib[4..8].fill(0);
            assert_eq!(read(&dib), Err("INVALID_IMAGE"));
        }
    }
}
