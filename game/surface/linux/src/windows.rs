//! System glyphs for the surface thread. A top-down DIB gives the atlas one coverage per pixel.
use exact_gpu_surface::{Bitmap, Font, Glyphs, Metrics, Pixels};
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::*;

pub(super) fn glyphs() -> Box<dyn Glyphs> {
    Box::new(System)
}

struct System;
struct Face {
    dc: HDC,
    font: HFONT,
    metrics: TEXTMETRICW,
}

impl Drop for Face {
    fn drop(&mut self) {
        // SAFETY: Releasing the private DC deselects its font.
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.font);
        }
    }
}

impl Face {
    fn new(font: &Font<'_>) -> Self {
        let family = match font.family {
            "ui-monospace" | "monospace" => "Consolas",
            "system-ui" | "sans-serif" => "Segoe UI",
            name => name,
        };
        let name: Vec<_> = family.encode_utf16().chain([0]).collect();
        // SAFETY: The name is terminated. The DC and selected font belong to this face.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null(), "cannot create a glyph context");
            let handle = CreateFontW(
                -(font.size.round().clamp(1., 1024.) as i32),
                0,
                0,
                0,
                font.weight.into(),
                font.italic.into(),
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                ANTIALIASED_QUALITY.into(),
                0,
                name.as_ptr(),
            );
            let mut face = Self {
                dc,
                font: handle,
                metrics: TEXTMETRICW::default(),
            };
            assert!(!handle.is_null() && !SelectObject(dc, handle).is_null());
            assert_ne!(GetTextMetricsW(dc, &mut face.metrics), 0);
            face
        }
    }

    fn width(&self, text: &[u16]) -> i32 {
        let mut size = Default::default();
        // SAFETY: The slice lives through the call, which writes one SIZE.
        unsafe { GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut size) };
        size.cx
    }
}

impl Glyphs for System {
    fn metrics(&mut self, font: &Font<'_>) -> Metrics {
        let face = Face::new(font);
        Metrics {
            advance: face.width(&[48]) as f32,
            ascent: face.metrics.tmAscent as f32,
            descent: face.metrics.tmDescent as f32,
        }
    }

    fn rasterize(&mut self, cluster: &str, font: &Font<'_>) -> Option<Bitmap> {
        if cluster.trim().is_empty() {
            return Some(Bitmap {
                size: [0, 0],
                left: 0,
                top: 0,
                pixels: Pixels::Alpha(Vec::new()),
            });
        }
        let face = Face::new(font);
        let text: Vec<_> = cluster.encode_utf16().collect();
        let h = face.metrics.tmHeight;
        let pad = h / 2;
        let w = face.width(&text).checked_add(2 * pad)?;
        if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
            return None;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let dc = face.dc;
        // SAFETY: The 32-bit rows have no padding. Flush before reading and release the
        // bitmap only after copying the coverage and restoring the previous selection.
        let pixels = unsafe {
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                return None;
            }
            bits.cast::<u32>().write_bytes(0, (w * h) as usize);
            let old = SelectObject(dc, bitmap);
            if old.is_null() {
                DeleteObject(bitmap);
                return None;
            }
            SetTextColor(dc, 0xffffff);
            SetBkColor(dc, 0);
            let drawn = TextOutW(dc, pad, 0, text.as_ptr(), text.len() as i32);
            GdiFlush();
            let rows = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize);
            let pixels = rows.iter().map(|&p| p as u8).collect();
            SelectObject(dc, old);
            DeleteObject(bitmap);
            if drawn == 0 {
                return None;
            }
            pixels
        };
        Some(Bitmap {
            size: [w as u32, h as u32],
            left: -pad,
            top: face.metrics.tmAscent,
            pixels: Pixels::Alpha(pixels),
        })
    }
}
