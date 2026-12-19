use super::*;

#[test]
fn a_variable_face_takes_each_weight_on_its_wght_axis() {
    let bytes = include_bytes!("../../../web/tests/fixtures/InterVariable.ttf");
    let mut fonts = Fonts::new();
    let mut width = |axis: Option<u16>| {
        let id = fonts.load_bundled_face("inter.ttf", bytes, axis).unwrap();
        let attrs = CfDictionary::text_attributes(fonts.font(id), None);
        CtLine::from_attributed(&CfAttributedString::new(&CfString::of("Weight"), &attrs)).width()
    };
    let (plain, regular, bold) = (width(None), width(Some(400)), width(Some(700)));
    assert_eq!(
        plain, regular,
        "Inter's default instance is its regular weight"
    );
    assert!(
        bold > regular,
        "wght 700 sets wider glyphs: {bold} <= {regular}"
    );
}
