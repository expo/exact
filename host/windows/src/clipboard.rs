//! Clipboard transfer for native Windows controls (LLP 1197 D2).
use windows::core::{Error, Owned, Result};
use windows::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
};

#[cfg(any(feature = "text-drag", feature = "field-drop"))]
pub(crate) const DRAG_BYTES: usize = 64 * 1024;

#[cfg(any(feature = "text-drag", feature = "field-drop"))]
pub(crate) fn drag_format() -> windows::Win32::System::Com::FORMATETC {
    use windows::Win32::System::Com::*;
    FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}

const TEXT: u32 = CF_UNICODETEXT.0 as u32;
const MAX_UNITS: usize = 8 * 1024 * 1024;

struct Clipboard;
impl Clipboard {
    fn open(hwnd: HWND) -> Result<Self> {
        unsafe { OpenClipboard(Some(hwnd))? };
        Ok(Self)
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

unsafe fn locked<T>(block: HGLOBAL, use_data: impl FnOnce(*mut u16) -> Result<T>) -> Result<T> {
    let data = GlobalLock(block);
    if data.is_null() {
        return Err(Error::from_thread());
    }
    let result = use_data(data.cast());
    // Releasing the last lock returns zero with ERROR_SUCCESS.
    SetLastError(ERROR_SUCCESS);
    if GlobalUnlock(block).is_err() && GetLastError() != ERROR_SUCCESS {
        return Err(Error::from_thread());
    }
    result
}

fn lf(units: impl Iterator<Item = u16>) -> impl Iterator<Item = u16> {
    let mut cr = false;
    units.filter_map(move |u| {
        let skip = cr && u == 10;
        cr = u == 13;
        (!skip).then_some(if cr { 10 } else { u })
    })
}

/// Copy Unicode text, including the case where a chunk ends between CR and LF.
/// The caller owns the window and decides whether the input may write.
pub fn write<'a>(hwnd: HWND, chunks: impl Iterator<Item = &'a str> + Clone) -> Result<()> {
    publish(hwnd, [(TEXT, unicode(chunks)?)], || true)
}

fn publish(
    hwnd: HWND,
    blocks: impl IntoIterator<Item = (u32, Owned<HGLOBAL>)>,
    current: impl FnOnce() -> bool,
) -> Result<()> {
    unsafe {
        // Finish allocation and conversion before disturbing the clipboard.
        let _clipboard = Clipboard::open(hwnd)?;
        if !current() {
            return Err(ERROR_CANCELLED.to_hresult().into());
        }
        EmptyClipboard()?;
        for (format, block) in blocks {
            SetClipboardData(format, Some(HANDLE(block.0)))?;
            std::mem::forget(block);
        }
        Ok(())
    }
}

pub(crate) fn unicode<'a>(chunks: impl Iterator<Item = &'a str> + Clone) -> Result<Owned<HGLOBAL>> {
    let mut size = 1;
    for unit in lf(chunks.clone().flat_map(str::encode_utf16)) {
        size += 1 + usize::from(unit == 10);
        if unit == 0 || size > MAX_UNITS {
            return Err(E_INVALIDARG.into());
        }
    }
    unsafe {
        let block = Owned::new(GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size * 2)?);
        locked(*block, |data| {
            // Leave the final zero from GlobalAlloc as the terminator.
            let mut dest = std::slice::from_raw_parts_mut(data, size - 1).iter_mut();
            for unit in lf(chunks.flat_map(str::encode_utf16)) {
                if unit == 0 {
                    return Err(E_INVALIDARG.into());
                }
                if unit == 10 {
                    *dest.next().ok_or(E_INVALIDARG)? = 13;
                }
                *dest.next().ok_or(E_INVALIDARG)? = unit;
            }
            if dest.len() != 0 {
                return Err(E_INVALIDARG.into());
            }
            Ok(())
        })?;
        Ok(block)
    }
}

#[cfg(feature = "clipboard-paste")]
pub fn has_text() -> bool {
    unsafe { IsClipboardFormatAvailable(TEXT).is_ok() }
}

#[cfg(feature = "clipboard-paste")]
pub fn paste(hwnd: HWND, multiline: bool) -> Result<Option<String>> {
    let text = unsafe {
        let _clipboard = Clipboard::open(hwnd)?;
        if !has_text() {
            return Ok(None);
        }
        let block = HGLOBAL(GetClipboardData(TEXT)?.0);
        decode(block, multiline, MAX_UNITS)?
    };
    Ok((!text.is_empty()).then_some(text))
}

#[cfg(feature = "clipboard-paste")]
unsafe fn decode(block: HGLOBAL, multiline: bool, units: usize) -> Result<String> {
    // GlobalSize includes any padding beyond the text terminator.
    let size = (GlobalSize(block) / 2).min(units);
    if size == 0 {
        return Err(E_INVALIDARG.into());
    }
    locked(block, |data| {
        let data = std::slice::from_raw_parts(data, size);
        let end = data.iter().position(|&u| u == 0).ok_or(E_INVALIDARG)?;
        // Each non-ASCII UTF-16 unit can need up to two extra UTF-8 bytes.
        let wide = data[..end].iter().filter(|&&u| u >= 128).count();
        let mut text = String::with_capacity(end + 2 * wide);
        let mut cr = false;
        for ch in char::decode_utf16(data[..end].iter().copied()) {
            let ch = ch.map_err(|_| E_INVALIDARG)?;
            if ch != '\r' && ch != '\n' {
                text.push(ch);
            } else if multiline && !(cr && ch == '\n') {
                text.push('\n');
            }
            cr = ch == '\r';
        }
        Ok(text)
    })
}

#[cfg(feature = "field-drop")]
pub(crate) unsafe fn dropped(block: HGLOBAL) -> Result<String> {
    // Each LF can arrive as a CRLF pair. Include the terminator.
    let text = decode(block, true, 2 * DRAG_BYTES + 1)?;
    if text.is_empty() || text.len() > DRAG_BYTES {
        return Err(E_INVALIDARG.into());
    }
    Ok(text)
}

#[cfg(feature = "fields")]
pub fn replacement(
    hwnd: HWND,
    store: &exact_windows_editor::tsf::Store,
    command: u32,
    multiline: bool,
) -> Result<Option<String>> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    store.stop_group();
    if command == WM_PASTE {
        return paste(hwnd, multiline);
    }
    if store.selection().is_empty() {
        return Ok(None);
    }
    if command == WM_CLEAR {
        return Ok(Some(String::new()));
    }
    write(hwnd, store.selected_rope()?.chunks())?;
    Ok((command == WM_CUT).then(String::new))
}

#[cfg(any(
    feature = "clipboard-image",
    feature = "clipboard-read-image",
    feature = "clipboard-rgba"
))]
const INTERVAL: windows_sys::core::PCWSTR = windows_sys::core::w!("ExactCopyInterval");

#[cfg(any(
    feature = "clipboard-image",
    feature = "clipboard-read-image",
    feature = "clipboard-rgba"
))]
fn interval(window: HWND) -> usize {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(window.0, INTERVAL) as usize }
}

/// Invalidate copies and pastes even when the same window regains focus during decoding.
#[cfg(any(
    feature = "clipboard-image",
    feature = "clipboard-read-image",
    feature = "clipboard-rgba"
))]
pub fn lost_focus(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetPropW;
    let next = interval(window).wrapping_add(1);
    unsafe { SetPropW(window.0, INTERVAL, next as _) };
}

#[cfg(any(feature = "clipboard-image", feature = "clipboard-rgba"))]
fn bitmap(width: u32, height: u32, rgba: &[u8]) -> Result<Owned<HGLOBAL>> {
    use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        biHeight: -(height as i32),
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    unsafe {
        let len = rgba.len();
        let block = Owned::new(GlobalAlloc(GMEM_MOVEABLE, size_of_val(&header) + len)?);
        locked(*block, |data| {
            let start = data.cast::<BITMAPINFOHEADER>();
            start.write(header);
            let pixels = std::slice::from_raw_parts_mut(start.add(1).cast::<u8>(), len);
            for (dest, pixel) in pixels.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
                // BI_RGB has no alpha. Composite on the white page of a plain editor.
                let white = |v: u8| 255 - ((255 - v as u16) * pixel[3] as u16 / 255) as u8;
                dest.copy_from_slice(&[white(pixel[2]), white(pixel[1]), white(pixel[0]), 0]);
            }
            Ok(())
        })?;
        Ok(block)
    }
}

#[cfg(feature = "clipboard-rgba")]
pub fn write_rgba(
    context: &crate::modules::Context,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> std::result::Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let window = crate::app_window().ok_or("No app window")?;
    copy_rgba(HWND(window), width, height, rgba, || {
        !context.cancelled() && unsafe { GetForegroundWindow() } == window
    })
}

#[cfg(feature = "clipboard-rgba")]
pub fn copy_rgba(
    window: HWND,
    width: u32,
    height: u32,
    rgba: &[u8],
    live: impl Fn() -> bool,
) -> std::result::Result<(), String> {
    use windows::Win32::System::Ole::CF_DIB;
    let count = u64::from(width) * u64::from(height);
    if !(1..=64_000_000).contains(&count) {
        return Err("RGBA dimensions must give 1 to 64000000 pixels".into());
    }
    if rgba.len() != count as usize * 4 {
        return Err(format!(
            "RGBA length must be {} bytes for {width} × {height}",
            count * 4
        ));
    }
    let focus = interval(window);
    let sequence = unsafe { GetClipboardSequenceNumber() };
    if !live() {
        return Err("write_rgba requires the active window".into());
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    let copy = || -> Result<()> {
        let format = unsafe { RegisterClipboardFormatW(windows::core::w!("PNG")) };
        if format == 0 {
            return Err(Error::from_thread());
        }
        let png = unsafe {
            let block = Owned::new(GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())?);
            locked(*block, |data| {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast(), bytes.len());
                Ok(())
            })?;
            block
        };
        drop(bytes);
        let dib = bitmap(width, height, rgba)?;
        publish(window, [(format, png), (CF_DIB.0.into(), dib)], || {
            live()
                && focus == interval(window)
                && sequence == unsafe { GetClipboardSequenceNumber() }
        })
    };
    copy().map_err(|e| e.to_string())
}

#[cfg(any(feature = "clipboard-image", feature = "clipboard-read-image"))]
pub struct Pictures(pub std::sync::Arc<crate::Artwork>);

#[cfg(any(feature = "clipboard-image", feature = "clipboard-read-image"))]
impl crate::modules::Service for Pictures {
    fn invoke(
        &mut self,
        context: &crate::modules::Context,
        operation: &str,
        _args: &crate::modules::Fields,
    ) -> std::result::Result<crate::modules::Json, String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let window = crate::app_window().ok_or("PermissionDenied: No app window")?;
        let live = || !context.cancelled() && unsafe { GetForegroundWindow() } == window;
        match operation {
            #[cfg(feature = "clipboard-read-image")]
            exact_core_plan::clipboard_identity::READ_IMAGE => self.read(HWND(window), live),
            #[cfg(feature = "clipboard-image")]
            exact_core_plan::clipboard_identity::WRITE_IMAGE => {
                use crate::modules::Json;
                let source = _args
                    .get("source")
                    .and_then(Json::as_str)
                    .ok_or("UNREADABLE_SOURCE")?;
                self.copy(HWND(window), source, live)?;
                Ok(Json::Null)
            }
            _ => Err(format!("Unknown clipboard operation {operation}")),
        }
    }
}

#[cfg(feature = "clipboard-image")]
impl Pictures {
    fn file(&self, source: &str, limit: u64) -> std::result::Result<Vec<u8>, &'static str> {
        use std::io::Read;
        #[cfg(feature = "clipboard-read-image")]
        if exact_linux_api::pasted::names(source) {
            return self
                .0
                .pasted
                .read(source, limit + 1)
                .ok_or("UNREADABLE_SOURCE");
        }
        let folder = self.0.folder.as_ref().ok_or("UNREADABLE_SOURCE")?;
        let input = exact_fs::open_data_file(folder, source).map_err(|_| "UNREADABLE_SOURCE")?;
        let mut file = Vec::new();
        input
            .take(limit + 1)
            .read_to_end(&mut file)
            .map_err(|_| "UNREADABLE_SOURCE")?;
        Ok(file)
    }

    pub fn copy(
        &self,
        window: HWND,
        source: &str,
        live: impl Fn() -> bool,
    ) -> std::result::Result<(), String> {
        use windows::Win32::System::Ole::CF_DIB;
        const LIMIT: u64 = 64 << 20;
        let focus = interval(window);
        let sequence = unsafe { GetClipboardSequenceNumber() };
        if !live() {
            return Err("writeImage requires the active window".into());
        }
        let file;
        let bytes = if let Some(picture) = self.0.pictures.get(source.trim_start_matches("./")) {
            picture
        } else {
            file = self.file(source, LIMIT)?;
            &file
        };
        if bytes.len() as u64 > LIMIT {
            return Err("PAYLOAD_TOO_LARGE".into());
        }
        let picture = exact_linux_api::copied_raster(bytes)?;
        let block =
            bitmap(picture.width, picture.height, &picture.rgba).map_err(|e| e.to_string())?;
        if !live() || focus != interval(window) {
            return Err("writeImage requires the active window".into());
        }
        publish(window, [(CF_DIB.0.into(), block)], || {
            live()
                && focus == interval(window)
                && sequence == unsafe { GetClipboardSequenceNumber() }
        })
        .map_err(|e| e.to_string())
    }
}

#[cfg(feature = "clipboard-read-image")]
fn offered(
    sequence: u32,
    format: u32,
) -> std::result::Result<(u32, Option<Vec<u8>>), &'static str> {
    use crate::paste::{LARGE, UNAVAILABLE};
    unsafe {
        let _clipboard = Clipboard::open(HWND::default()).map_err(|_| UNAVAILABLE)?;
        if sequence != GetClipboardSequenceNumber() {
            return Err(UNAVAILABLE);
        }
        // A delayed owner may render the format during GetClipboardData.
        let handle = GetClipboardData(format);
        let rendered = GetClipboardSequenceNumber();
        let Ok(handle) = handle else {
            return Ok((rendered, None));
        };
        let block = HGLOBAL(handle.0);
        let size = GlobalSize(block);
        if size > exact_pkg_clipboard::MAX_CLIPBOARD_BYTES {
            return Err(LARGE);
        }
        let bytes = locked(block, |data| {
            Ok(std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec())
        });
        Ok((rendered, bytes.ok()))
    }
}

#[cfg(feature = "clipboard-read-image")]
impl Pictures {
    /// Try another format only while the same copy is on the clipboard.
    pub fn read(
        &self,
        window: HWND,
        live: impl Fn() -> bool,
    ) -> std::result::Result<crate::modules::Json, String> {
        use crate::paste::{paste, within, DENIED, INVALID, UNAVAILABLE};
        use std::time::Duration;
        use windows::core::w;
        use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5};
        const WAIT: Duration = Duration::from_secs(5);
        let focus = interval(window);
        let active = || live() && interval(window) == focus;
        let mut sequence = unsafe { GetClipboardSequenceNumber() };
        let formats = [
            w!("PNG"),
            w!("image/png"),
            w!("JPEG"),
            w!("image/jpeg"),
            w!("WebP"),
            w!("image/webp"),
        ];
        let encoded = formats
            .into_iter()
            .map(|name| (unsafe { RegisterClipboardFormatW(name) }, false));
        let bitmaps = [CF_DIBV5, CF_DIB].map(|kind| (kind.0.into(), true));
        let mut failure = None;
        if !active() {
            return Err(DENIED.into());
        }
        for (format, dib) in encoded.chain(bitmaps) {
            if format == 0 || unsafe { IsClipboardFormatAvailable(format) }.is_err() {
                continue;
            }
            if !active() {
                return Err(DENIED.into());
            }
            let (rendered, bytes) = within(WAIT, move || offered(sequence, format))?;
            sequence = rendered;
            let Some(bytes) = bytes else {
                failure.get_or_insert(UNAVAILABLE);
                continue;
            };
            if !active() {
                return Err(DENIED.into());
            }
            let folder = self.0.folder.as_deref().ok_or("SAVE_FAILED")?;
            match paste(&self.0.pasted, folder, dib, &bytes, active) {
                Err(INVALID) => {
                    failure.get_or_insert(INVALID);
                }
                result => return result.map_err(String::from),
            }
        }
        if let Some(error) = failure {
            return Err(error.into());
        }
        Ok(serde_json::json!({"path": null, "type": null, "width": null, "height": null}))
    }
}
