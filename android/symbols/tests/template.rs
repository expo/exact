use contract_lower::icons::current_color_symbol;
use exact_android_symbols::encode_symbol;

#[test]
fn a_tinted_template_keeps_its_hole_on_the_canvas() {
    let svg = r#"<svg viewBox="0 0 8 8" fill="currentColor" fill-rule="evenodd">
        <path d="M0 0H8V8H0Z"/><path d="M2 2H6V6H2Z"/>
    </svg>"#;
    let symbol = current_color_symbol(svg).unwrap();
    assert_eq!(
        encode_symbol(&symbol).as_deref(),
        Some("exact-vec:0,0,8,8,3:M0,0;L8,0;L8,8;L0,8;Z;M2,2;L6,2;L6,6;L2,6;Z;")
    );
    assert!(current_color_symbol(&svg.replace("currentColor", "#123456")).is_err());
}

#[test]
fn templates_observe_the_icon_size_limit() {
    let svg = r#"<svg viewBox="0 0 8 8" fill="currentColor"><path d="M0 0H8V8Z"/></svg>"#;
    let mut text = format!("{svg}{}", " ".repeat(64 * 1024 - svg.len()));
    assert!(current_color_symbol(&text).is_ok());
    text.push(' ');
    assert!(current_color_symbol(&text).is_err());
}
