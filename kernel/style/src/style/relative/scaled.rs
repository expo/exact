/// UIFontMetrics follows the line pitch relative to Large, rounded to whole points.
/// If the rounded size is zero UIKit leaves the face at its original size.
pub fn points(base: f32, pitch: f32, large: f32) -> f32 {
    let size = f64::from(base) * f64::from(pitch) / f64::from(large);
    // At AX4 the headline curve falls just below 51/22. UIKit gives a
    // 33-point face 76 points at this tie on iOS 26.5 and 27.3.
    let size = if pitch == 51. && large == 22. {
        size.next_down()
    } else {
        size
    };
    let rounded = (size + 0.5) as u32;
    if rounded == 0 {
        base
    } else {
        rounded as f32
    }
}

#[test]
fn half_point_sizes_follow_ui_font_metrics() {
    assert_eq!(points(20.5, 28., 28.), 21.);
    assert_eq!(points(33., 51., 22.), 76.);
    assert_eq!(points(0.25, 19., 22.), 0.25);
}
