//! Windows reports the accent separately from the contrast theme.
use display::paint::{Contrast, Desktop};
use std::sync::Mutex;

pub(super) fn update(
    current: &Mutex<Desktop>,
    contrast: Option<Contrast>,
    accent: impl FnOnce() -> Option<[u8; 3]>,
    colorization: impl FnOnce() -> Option<u32>,
) -> bool {
    let next = match contrast {
        Some(theme) => Desktop::Contrast(theme),
        None => {
            // DWM's alpha describes glass blending. A control needs an opaque fill.
            let rgb = accent().or_else(|| {
                let [_, r, g, b] = colorization()?.to_be_bytes();
                Some([r, g, b])
            });
            Desktop::Accent(rgb.map(|[r, g, b]| u32::from_be_bytes([r, g, b, 255])))
        }
    };
    std::mem::replace(&mut *current.lock().unwrap(), next) != next
}

#[test]
fn colour_notifications_wake_only_for_a_new_palette() {
    let current = Mutex::default();
    let notify = |rgb| update(&current, None, || rgb, || Some(0x70123456));
    assert!(notify(Some([0, 85, 204])));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(Some(0x0055ccff)));
    assert!(!notify(Some([0, 85, 204])));
    assert!(notify(None));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(Some(0x123456ff)));
    assert!(!notify(None));
    assert!(update(&current, None, || None, || None));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(None));
}
