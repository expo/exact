//! Windows reports the accent separately from the contrast theme.
use display::paint::{Contrast, Desktop};
use std::sync::Mutex;

pub(super) fn update(
    current: &Mutex<Desktop>,
    contrast: impl Fn() -> Option<Contrast>,
    accent: impl Fn() -> Option<[u8; 3]>,
    colorization: impl Fn() -> Option<u32>,
) -> bool {
    // A notification can finish while another thread is reading Windows' colours.
    // Read again in that case, without holding the lock across a system call.
    let mut before = *current.lock().unwrap();
    loop {
        let next = match contrast() {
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
        let mut now = current.lock().unwrap();
        if *now == next {
            return false;
        }
        if *now == before {
            *now = next;
            return true;
        }
        before = *now;
    }
}

#[test]
fn colour_notifications_wake_only_for_a_new_palette() {
    let current = Mutex::default();
    let notify = |rgb| update(&current, || None, || rgb, || Some(0x70123456));
    assert!(notify(Some([0, 85, 204])));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(Some(0x0055ccff)));
    assert!(!notify(Some([0, 85, 204])));
    assert!(notify(None));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(Some(0x123456ff)));
    assert!(!notify(None));
    assert!(update(&current, || None, || None, || None));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(None));
}

#[test]
fn a_colour_notification_during_startup_wins_over_the_initial_read() {
    let current = Mutex::default();
    let accent = std::cell::Cell::new([0, 85, 204]);
    let read = || {
        let next = [255, 204, 0];
        let old = accent.replace(next);
        if old != next {
            std::thread::scope(|scope| {
                scope.spawn(|| assert!(update(&current, || None, || Some(next), || None)));
            });
        }
        Some(old)
    };
    assert!(!update(&current, || None, read, || None));
    assert_eq!(*current.lock().unwrap(), Desktop::Accent(Some(0xffcc00ff)));
}
