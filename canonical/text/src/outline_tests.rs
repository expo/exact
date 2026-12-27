use super::*;

/// The closed outline through `points`, as the pen would collect it.
fn outline(contours: &[&[Point]]) -> Vec<Line> {
    let mut lines = Lines {
        scale: 1.,
        right: 0.,
        start: [0.; 2],
        at: [0.; 2],
        out: vec![],
    };
    for points in contours {
        lines.at = points[0];
        for &point in points[1..].iter().chain([&points[0]]) {
            lines.line(point);
        }
    }
    lines.out
}

fn square(left: f64, top: f64, side: f64) -> [Point; 4] {
    let (right, bottom) = (left + side, top + side);
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}

fn covered(contours: &[&[Point]]) -> Vec<u8> {
    fill(&outline(contours)).unwrap().coverage
}

#[test]
fn overlapping_contours_cover_their_union() {
    let (a, b) = (square(0.25, 0., 1.), square(0.5, 0., 1.));
    // The first pixel holds three quarters of one and half of the other, which lies in it.
    assert_eq!(covered(&[&a, &b]), [191, 128]);
    // Two contours that share no area add.
    let (a, b) = (square(0., 0., 0.5), square(0.5, 0.5, 0.5));
    assert_eq!(covered(&[&a, &b]), [128]);
}

#[test]
fn a_contour_wound_the_other_way_is_a_hole() {
    let outer = square(0., 0., 3.);
    let mut hole = square(1., 1., 1.);
    hole.reverse();
    assert_eq!(covered(&[&outer, &hole])[3..6], [255, 0, 255]);
    // Wound the same way it is not.
    hole.reverse();
    assert_eq!(covered(&[&outer, &hole])[3..6], [255; 3]);
}

#[test]
fn lines_that_cross_inside_a_pixel_cover_both_triangles() {
    let bow: [Point; 4] = [[0., 0.], [1., 1.], [1., 0.], [0., 1.]];
    assert_eq!(covered(&[&bow]), [128]);
}

fn key(ch: char, size: f32, weight: u16) -> GlyphKey {
    let glyph = inter().charmap().map(ch).unwrap();
    GlyphKey {
        face: Face(u32::from(weight)),
        glyph: glyph.to_u32() as u16,
        size: size.to_bits(),
        scale: 1f32.to_bits(),
        quarter: 1,
    }
}

/// The part of each pixel inside an outline by its winding number at a grid of points: slower
/// and less exact than `fill`, and sharing nothing with it.
fn sampled(key: &GlyphKey, mask: &Mask) -> Vec<f64> {
    const SIDE: usize = 24;
    let lines = lines(key).unwrap();
    let inside = |x: f64, y: f64| {
        let left = |line: &&Line| line.from[1] <= y && y < line.to[1] && line.x(y) <= x;
        lines
            .iter()
            .filter(left)
            .map(|line| line.winding)
            .sum::<i32>()
            != 0
    };
    let step = |i: usize| (i as f64 + 0.5) / SIDE as f64;
    let pixel = |i: usize| {
        let x = f64::from(mask.left) + (i % mask.width as usize) as f64;
        let y = f64::from(mask.top) + (i / mask.width as usize) as f64;
        let points = (0..SIDE * SIDE).filter(|p| inside(x + step(p % SIDE), y + step(p / SIDE)));
        points.count() as f64 / (SIDE * SIDE) as f64
    };
    (0..mask.coverage.len()).map(pixel).collect()
}

/// The most a pixel differs from the sampled outline.
fn worst(key: &GlyphKey, mask: &Mask) -> f64 {
    let by = |(byte, part): (&u8, f64)| (f64::from(*byte) / 255. - part).abs();
    mask.coverage
        .iter()
        .zip(sampled(key, mask))
        .map(by)
        .fold(0., f64::max)
}

/// An upright edge falls between two of 24 samples, so a sampled pixel is up to 1/48 wrong.
const WITHIN: f64 = 0.03;

#[test]
fn a_glyph_covers_what_its_outline_encloses() {
    // Letters whose contours overlap, and one with a hole.
    for (ch, size, weight) in [
        ('&', 14., 400),
        ('t', 17., 700),
        ('e', 12., 900),
        ('W', 13., 250),
    ] {
        let key = key(ch, size, weight);
        let worst = worst(&key, &rasterize(&key).unwrap());
        assert!(worst < WITHIN, "{ch}: {worst}");
    }
}

#[test]
fn seeded_glyph_a_quarter_pixel_off_is_refused() {
    let key = key('e', 12., 900);
    let mask = rasterize(&GlyphKey { quarter: 0, ..key }).unwrap();
    assert!(worst(&key, &mask) >= WITHIN);
}

#[test]
fn a_space_has_no_mask_and_a_quarter_pixel_moves_ink() {
    assert_eq!(rasterize(&key(' ', 16., 400)), None);
    let first = key('l', 16., 400);
    let second = GlyphKey {
        quarter: 3,
        ..first
    };
    let ink = |key| -> f64 {
        let mask = rasterize(key).unwrap();
        mask.coverage.iter().map(|byte| f64::from(*byte)).sum()
    };
    assert_ne!(rasterize(&first), rasterize(&second));
    assert!((ink(&first) - ink(&second)).abs() < 30.);
}
