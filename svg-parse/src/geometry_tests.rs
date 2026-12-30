use super::*;

#[test]
fn view_box_refuses_a_stray_comma_and_a_negative_size() {
    for malformed in ["1,,2 3 4", "1, ,2 3 4", ",0 0 3 4", "0 0 3 4,", "0 0 3-4"] {
        assert_eq!(parse_view_box(malformed), None, "{malformed}");
    }
    let rect = parse_view_box(" -1, .5 3e1 , 0 ").unwrap();
    assert_eq!((rect.x, rect.y, rect.width), (-1., 0.5, 30.));
    assert!(view_box_transform(Some(rect), None, 10., 10.).is_none());
}

#[test]
fn invalid_geometry_never_becomes_a_partial_path_or_infinite_box() {
    let wide = Path(vec![Seg::Move(-2e38, 0.), Seg::Line(2e38, 1.)]);
    assert!(wide.bounds().is_none());
    assert_eq!(wide.transformed(scale(2., 1.)), Path::default());
    let invalid = Path(vec![
        Seg::Move(1., 1.),
        Seg::Cubic(0., f32::NAN, 0., 1., 2., 2.),
    ]);
    assert!(invalid.bounds().is_none());
    assert_eq!(invalid.transformed(IDENTITY), Path::default());
    let large = Path(vec![Seg::Move(2e38, 2e38), Seg::Close]);
    assert_eq!(
        large.transformed([2., 0., -2., 1., 1., 0.]),
        Path(vec![Seg::Move(1., 2e38), Seg::Close])
    );
}

#[test]
fn affine_inverse_checks_the_result_after_division() {
    let large = scale(1e25, 1e25);
    assert_eq!(invert(large), Some(scale(1. / large[0], 1. / large[3])));
    let shifted = invert([1., 0., 0., 3., 2e38, 0.]).unwrap();
    assert_eq!(shifted[4], -2e38);
    assert!(invert([0.25, 0., 0., 1., 2e38, 0.]).is_none());
    assert!(invert(scale(0., 3.)).is_none());
}
