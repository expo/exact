#![cfg(all(windows, feature = "clipboard-image"))]
//! The only test in this process owns a separate window station and clipboard.
#[path = "desktop/isolated.rs"]
mod isolated;

use exact_windows::clipboard::write_image;
use windows::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*, Ole::CF_DIB, StationsAndDesktops::*},
    UI::WindowsAndMessaging::*,
};
use windows_core::{w, Owned, Result};

struct Restore(HWINSTA);

impl Drop for Restore {
    fn drop(&mut self) {
        unsafe { SetProcessWindowStation(self.0).unwrap() }
    }
}

#[test]
#[ignore = "requires a new noninteractive Windows window station"]
fn a_bitmap_keeps_row_and_channel_order_and_survives_a_bad_copy() -> Result<()> {
    let mut bytes = vec![];
    let mut png = png::Encoder::new(&mut bytes, 1, 2);
    png.set_color(png::ColorType::Rgb);
    png.write_header()
        .unwrap()
        .write_image_data(&[255, 0, 0, 0, 0, 255])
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
        let _desktop = isolated::enter()?;
        assert_eq!(GetProcessWindowStation()?, *station);
        let window = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Copy"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )?;
        write_image(&bytes, || Some(window)).unwrap();
        let sequence = GetClipboardSequenceNumber();
        assert!(write_image(&bytes[..20], || Some(window)).is_err());
        assert!(write_image(&bytes, || None).is_err());
        assert_eq!(GetClipboardSequenceNumber(), sequence);
        OpenClipboard(Some(window))?;
        let block = HGLOBAL(GetClipboardData(CF_DIB.0.into())?.0);
        assert!(GlobalSize(block) >= 48);
        let raw = GlobalLock(block);
        assert!(!raw.is_null());
        let dib = std::slice::from_raw_parts(raw.cast::<u8>(), 48);
        assert_eq!(&dib[..8], &[40, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(&dib[8..12], &(-2i32).to_le_bytes());
        assert_eq!(&dib[12..16], &[1, 0, 32, 0]);
        assert_eq!(&dib[40..], &[0, 0, 255, 0, 255, 0, 0, 0]);
        let _ = GlobalUnlock(block);
        CloseClipboard()?;
        DestroyWindow(window)?;
    }
    Ok(())
}
