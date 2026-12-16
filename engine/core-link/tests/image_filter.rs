#[test]
fn uikit_accepts_blur_on_an_image_leaf() {
    let p = contract::compile(
        r#"component App
  view
    image "assets/photo.png" alt="Photo" width=100 height=80 filter="blur(4px)"
"#,
    )
    .unwrap();
    exact_core_link::admit_ios(&p, false).unwrap();
}
