#[test]
fn only_apple_hosts_take_face_options() {
    let marker = exact_plan::code_links::FACE_OPTIONS;
    for (name, attribute) in [
        ("font_variant_caps", r#"font-variant-caps="small-caps""#),
        ("symbol_variant", r#"-exact-symbol-variant="fill""#),
        ("allows_tightening", "-exact-allows-tightening=true"),
    ] {
        let page = |attribute: &str| {
            let source = format!(
                "component App:\n  view:\n    column:\n      text \"Read Later\" {attribute}\n"
            );
            contract::compile(&source).unwrap()
        };
        let plan = page(attribute);
        for (plan, linked) in [(&plan, true), (&page(""), false)] {
            for product in [
                exact_core_link::emit_uikit(plan, false, false, true, false),
                exact_core_link::emit_appkit(plan, false, false, true, false),
            ] {
                assert_eq!(product.unwrap().contains(marker), linked, "{name}");
            }
        }
        for refusal in [
            exact_core_link::emit_android(&plan)
                .unwrap_err()
                .to_string(),
            exact_core_link::emit(&plan).unwrap_err().to_string(),
        ] {
            assert!(refusal.contains(&format!("style.{name}")), "{refusal}");
        }
    }
}

#[test]
fn symbol_replacement_is_an_apple_image_effect() {
    let plan = |face: &str| {
        contract::compile(&format!(
            r#"component App:
  state playing = false
  action toggle:
    playing = !playing
  view:
    button press=toggle aria-label=(playing ? "Pause" : "Play"):
      {face}
"#
        ))
        .unwrap()
    };
    let image = r#"image (playing ? "symbol:pause-fill" : "symbol:play-fill") -exact-symbol-effect="replace""#;
    let play = plan(image);
    for emit in [exact_core_link::emit_uikit, exact_core_link::emit_appkit] {
        let linked = emit(&play, true, true, true, true).unwrap();
        assert!(linked.contains("symbol_replace(1)"));
        for face in [
            image.replace("replace", "bounce"),
            r#"text "Play" -exact-symbol-effect="replace""#.into(),
        ] {
            let error = emit(&plan(&face), true, true, true, true).unwrap_err();
            assert!(error.to_string().contains("style.symbol_effect"), "{error}");
        }
    }
    assert!(exact_core_link::emit_android(&play)
        .unwrap_err()
        .to_string()
        .contains("style.symbol_effect"));
}
