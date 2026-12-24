use super::*;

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
