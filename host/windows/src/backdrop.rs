//! The Windows painter has finished the page but has yet to draw the tint or card.
use crate::Frame;

pub(crate) struct Effects {
    pub composition: bool,
    pub transparency: bool,
    pub saving_power: bool,
}

impl Effects {
    pub(crate) fn blur(self, frame: &mut Frame, sigma: f32) {
        if !self.composition || !self.transparency || self.saving_power || frame.pixels.len() <= 1 {
            return;
        }
        // The filter treats all four premultiplied channels alike, including alpha.
        let bytes = frame.pixels.iter().flat_map(|p| p.to_ne_bytes()).collect();
        let page = image::RgbaImage::from_raw(frame.width, frame.height, bytes).unwrap();
        let filtered = image::imageops::fast_blur(&page, sigma);
        frame.mark(frame.bounds());
        for (pixel, rgba) in frame.pixels.iter_mut().zip(filtered.pixels()) {
            *pixel = u32::from_ne_bytes(rgba.0);
        }
    }
}

#[test]
fn seeded_each_system_limit_leaves_the_edge_sharp() {
    for (composition, transparency, saving_power, sharp) in [
        (false, true, false, true),
        (true, false, false, true),
        (true, true, true, true),
        (true, true, false, false),
    ] {
        let mut frame = Frame::new(32, 8, 0xffffffff);
        for row in frame.pixels.chunks_exact_mut(32) {
            row[..16].fill(0xff000000);
        }
        let page = frame.pixels.clone();
        Effects {
            composition,
            transparency,
            saving_power,
        }
        .blur(&mut frame, 4.);
        assert_eq!(page == frame.pixels, sharp);
    }
}
