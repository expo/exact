#![cfg(all(windows, feature = "clipboard-image"))]
//! The only test in this process owns a separate window station and clipboard.
#[path = "desktop/isolated.rs"]
mod isolated;
#[allow(dead_code)]
#[path = "desktop/process.rs"]
mod process;

use exact_windows::{
    clipboard::{self, Pictures},
    Artwork,
};
use std::{cell::Cell, fs};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::{GetObjectW, BITMAP, HGDIOBJ},
    System::{
        DataExchange::*,
        Memory::*,
        Ole::{CF_BITMAP, CF_DIB, CF_UNICODETEXT},
        StationsAndDesktops::*,
        Threading::*,
    },
    UI::WindowsAndMessaging::*,
};
use windows_core::{w, Owned, Result};

struct Restore(HWINSTA);

impl Drop for Restore {
    fn drop(&mut self) {
        unsafe { SetProcessWindowStation(self.0).unwrap() }
    }
}

fn check_bitmap() -> Result<()> {
    unsafe {
        OpenClipboard(None)?;
        let block = HGLOBAL(GetClipboardData(CF_DIB.0.into())?.0);
        assert!(GlobalSize(block) >= 56);
        let raw = GlobalLock(block);
        assert!(!raw.is_null());
        let dib = std::slice::from_raw_parts(raw.cast::<u8>(), 56);
        assert_eq!(&dib[..8], &[40, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(&dib[8..12], &2i32.to_le_bytes());
        assert_eq!(&dib[12..16], &[1, 0, 32, 0]);
        assert_eq!(&dib[20..24], &16u32.to_le_bytes());
        assert_eq!(
            &dib[40..],
            &[255, 0, 0, 0, 255, 255, 255, 0, 0, 0, 255, 0, 127, 127, 127, 0]
        );
        let _ = GlobalUnlock(block);

        // Readers can ask Windows to synthesize a bitmap from the DIB.
        let handle = GetClipboardData(CF_BITMAP.0.into())?;
        let mut bitmap = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        let read = GetObjectW(
            HGDIOBJ(handle.0),
            size,
            Some(std::ptr::from_mut(&mut bitmap).cast()),
        );
        CloseClipboard()?;
        assert_eq!(read, size);
        assert_eq!((bitmap.bmWidth, bitmap.bmHeight), (2, 2));
    }
    Ok(())
}

#[test]
#[ignore = "requires a new noninteractive Windows window station"]
fn a_bitmap_keeps_row_and_channel_order_and_survives_a_bad_copy() -> Result<()> {
    if let Ok(desktop) = std::env::var("EXACT_PASTE_DESKTOP") {
        assert!(desktop.starts_with("ExactReflow"));
        assert!(isolated::private(&desktop.into())?);
        check_bitmap()?;
        return Ok(());
    }
    let mut bytes = vec![];
    let mut png = png::Encoder::new(&mut bytes, 2, 2);
    png.set_color(png::ColorType::Rgba);
    png.write_header()
        .unwrap()
        .write_image_data(&[255, 0, 0, 255, 0, 0, 0, 128, 0, 0, 255, 255, 255, 0, 0, 0])
        .unwrap();
    unsafe {
        let name = windows_core::HSTRING::from(format!("ExactClipboard{}", std::process::id()));
        let rights = WINSTA_CREATEDESKTOP
            | WINSTA_ACCESSCLIPBOARD
            | WINSTA_ACCESSGLOBALATOMS
            | WINSTA_READATTRIBUTES;
        let station = Owned::new(CreateWindowStationW(
            &name,
            CWF_CREATE_ONLY,
            rights as u32,
            None,
        )?);
        let prior = Restore(GetProcessWindowStation()?);
        assert_ne!(*station, prior.0);
        SetProcessWindowStation(*station)?;
        let private = isolated::enter()?;
        assert_eq!(GetProcessWindowStation()?, *station);
        let window = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Copy"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )?;
        // The station itself stays invisible. Check the window’s own visibility bit.
        let visible = || GetWindowLongW(window, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        assert!(visible());
        let folder = tempfile::tempdir().unwrap();
        let mut art = Artwork::default();
        let data_dir = folder.path().join("dev.example.paste");
        fs::create_dir(&data_dir).unwrap();
        art.folder = Some(data_dir.clone());
        let asset = "assets/dots.png";
        art.pictures.insert(asset.into(), bytes.clone());
        let mut pictures = Pictures::new(art.into());
        #[cfg(feature = "clipboard-rgba")]
        {
            let pixels = [255, 0, 0, 255, 0, 0, 0, 128, 0, 0, 255, 255, 255, 0, 0, 0];
            clipboard::copy_rgba(window, 2, 2, &pixels, || true).unwrap();
            check_bitmap()?;
            let before = GetClipboardSequenceNumber();
            let error = clipboard::copy_rgba(window, 2, 2, &pixels[..15], || true).unwrap_err();
            assert!(error.contains("RGBA length"), "{error}");
            assert!(clipboard::copy_rgba(window, u32::MAX, u32::MAX, &[], || true).is_err());
            let active = Cell::new(true);
            assert!(clipboard::copy_rgba(window, 2, 2, &pixels, || active.replace(false)).is_err());
            assert_eq!(GetClipboardSequenceNumber(), before);
            OpenClipboard(None)?;
            let block = HGLOBAL(GetClipboardData(RegisterClipboardFormatW(w!("PNG")))?.0);
            let raw = GlobalLock(block);
            assert!(!raw.is_null());
            let bytes = std::slice::from_raw_parts(raw.cast::<u8>(), GlobalSize(block));
            let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
                .read_info()
                .unwrap();
            let mut decoded = [0; 16];
            let info = reader.next_frame(&mut decoded).unwrap();
            assert_eq!((info.width, info.height), (2, 2));
            assert_eq!(decoded, pixels);
            let _ = GlobalUnlock(block);
            CloseClipboard()?;
            #[cfg(feature = "clipboard-read-image")]
            {
                let png = pictures.read(window, || true).unwrap();
                let path = png["path"].as_str().unwrap();
                pictures.copy(window, path, || true).unwrap();
                check_bitmap()?;
            }
        }
        let file = data_dir.join("dots.png");
        let data = "app:/data/dots.png";
        fs::write(&file, &bytes).unwrap();
        for source in [asset, "./assets/dots.png", data] {
            pictures.copy(window, source, || true).unwrap();
        }
        let sequence = GetClipboardSequenceNumber();
        #[cfg(feature = "clipboard-read-image")]
        {
            let read = pictures.read(window, || true).unwrap();
            assert_eq!(read["type"], "image/png");
            assert_eq!(read["width"], 2);
            assert_eq!(read["height"], 2);
            let path = read["path"].as_str().unwrap();
            assert!(exact_linux_api::pasted::names(path));
            assert_eq!(fs::read_dir(&data_dir).unwrap().count(), 1);
            assert_eq!(GetClipboardSequenceNumber(), sequence);
            assert!(pictures
                .read(window, || false)
                .unwrap_err()
                .contains("PermissionDenied"));
        }
        fs::write(&file, &bytes[..20]).unwrap();
        assert!(pictures.copy(window, data, || true).is_err());
        fs::File::create(file)
            .unwrap()
            .set_len((64 << 20) + 1)
            .unwrap();
        assert_eq!(
            pictures.copy(window, data, || true).unwrap_err(),
            "PAYLOAD_TOO_LARGE"
        );
        assert_eq!(
            pictures
                .copy(window, "assets/missing.png", || true)
                .unwrap_err(),
            "UNREADABLE_SOURCE"
        );
        let active = Cell::new(true);
        assert!(pictures
            .copy(window, asset, || active.replace(false))
            .is_err());
        let active = Cell::new(true);
        assert!(pictures
            .copy(window, asset, || {
                if !active.replace(false) {
                    clipboard::lost_focus(window);
                }
                true
            })
            .is_err());
        assert_eq!(GetClipboardSequenceNumber(), sequence);
        let _ = ShowWindow(window, SW_HIDE);
        assert!(!visible());
        let desktop = private.as_ref().to_string();
        let address = windows_core::HSTRING::from(format!("{name}\\{desktop}"));
        let exe = std::env::current_exe().unwrap();
        let (child, _) = process::start_with(
            &address,
            exe.to_str().unwrap(),
            &format!(
                "--ignored --exact {}",
                std::thread::current().name().unwrap()
            ),
            Some(&[("EXACT_PASTE_DESKTOP", &desktop)]),
        )?;
        assert_eq!(WaitForSingleObject(*child.0, 10000), WAIT_OBJECT_0);
        let mut code = 0;
        GetExitCodeProcess(*child.0, &mut code)?;
        assert_eq!(code, 0);
        let started = Cell::new(false);
        let newer = Cell::new(false);
        assert!(pictures
            .copy(window, asset, || {
                if started.replace(true) && !newer.replace(true) {
                    clipboard::write(window, ["newer"].into_iter()).unwrap();
                }
                true
            })
            .is_err());
        assert!(IsClipboardFormatAvailable(CF_UNICODETEXT.0.into()).is_ok());
        #[cfg(feature = "clipboard-read-image")]
        {
            let empty = pictures.read(window, || true).unwrap();
            assert_eq!(
                empty,
                serde_json::json!({"path":null, "type":null, "width":null, "height":null})
            );
            drop(pictures);
            let tmp = folder.path().join("tmp/dev.example.paste");
            assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);
        }
        DestroyWindow(window)?;
    }
    Ok(())
}
