//! Geometry and colour shared by the window and its CPU presenter (LLP 1197 D1).
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

#[derive(Default)]
pub(crate) struct Caption {
    inset: AtomicU64,
    pub contrast: AtomicBool,
    color: AtomicU32,
}

impl Caption {
    pub fn reserve(&self, width: i32, height: i32) {
        let packed = (width as u64) << 32 | height as u64;
        self.inset.store(packed, Ordering::Release);
    }

    pub fn bounds(&self, right: i32) -> (i32, i32) {
        let packed = self.inset.load(Ordering::Acquire);
        let width = (packed >> 32) as i32;
        (right.saturating_sub(width).max(0), packed as i32)
    }

    pub fn changed(&self, page: u32) -> bool {
        self.color.swap(page, Ordering::Relaxed) != page
    }

    // Zero hands the caption back to the system. An opaque page keeps its ARGB.
    pub fn tint(&self, frame: &display::Frame, width: u32) -> u32 {
        let (left, height) = self.bounds(width as i32);
        // The caption spans both the left panel and the toolbar beside the buttons.
        if height == 0
            || self.contrast.load(Ordering::Acquire)
            || frame.pixel(0, 0).is_some_and(|p| p >> 24 != 255)
        {
            return 0;
        }
        let beside = (left - 1).max(0) as u32;
        let x = u64::from(beside) * u64::from(frame.width) / u64::from(width.max(1));
        frame
            .pixel(x as i32, 0)
            .filter(|p| p >> 24 == 255)
            .unwrap_or(0)
    }
}

#[test]
fn seeded_buttons_follow_the_right_edge_and_leave_no_inset_in_full_screen() {
    let caption = Caption::default();
    caption.reserve(140, 32);
    assert_eq!(caption.bounds(640), (500, 32));
    assert_eq!(caption.bounds(720), (580, 32));
    assert_eq!(caption.bounds(120), (0, 32));
    caption.reserve(0, 0);
    assert_eq!(caption.bounds(720), (720, 0));
}

#[test]
fn seeded_caption_follows_the_scaled_page_unless_windows_supplies_the_colour() {
    let caption = Caption::default();
    caption.reserve(2, 1);
    let page = 0xff10_1820;
    let mut frame = display::Frame {
        width: 4,
        height: 1,
        pixels: vec![page, page, page, 0xff00_ff00],
    };
    assert_eq!(caption.tint(&frame, 8), page);
    assert!(caption.changed(page));
    assert!(!caption.changed(page));
    frame.pixels[2] = 0x8008_0c10;
    assert_eq!(caption.tint(&frame, 8), 0);
    frame.pixels[2] = page;
    frame.pixels[0] = 0;
    assert_eq!(caption.tint(&frame, 8), 0);
    frame.pixels = vec![page];
    caption.contrast.store(true, Ordering::Release);
    assert_eq!(caption.tint(&frame, 8), 0);
    assert!(caption.changed(0));
    caption.contrast.store(false, Ordering::Release);
    assert_eq!(caption.tint(&frame, 8), page);
    assert!(caption.changed(page));
}
