use super::{lower_options_at_tier, package_view};

#[test]
fn local_font_props_take_one_css_spelling() {
    let check = |attrs: &str| {
        package_view(
            &format!("component App:\n  view:\n    audio-panel {attrs}\n"),
            contract_lower::DeclaredView {
                extension: "local/audio".into(),
                props: ["fontSize", "fontFamily"]
                    .map(|name| (name.into(), "string".into()))
                    .into(),
                ..Default::default()
            },
        )
    };
    check(r#"font-size="21px" font-family="Georgia""#).unwrap();
    for (attrs, remedy) in [
        ("font-size=21", "`font-size`"),
        ("font-family=21", "`font-family`"),
        (r#"fontSize="21px""#, "font-size"),
        (r#"fontFamily="Georgia""#, "font-family"),
        (r#"font-size="21px" fontSize="18px""#, "font-size"),
    ] {
        let errors = check(attrs).unwrap_err();
        assert!(errors[0].message.contains(remedy), "{attrs}: {errors:?}");
    }
    let repeated = "component App:\n  view:\n    audio-panel font-size=12 font-size=18\n";
    assert_eq!(
        contract_syntax::parse(repeated).unwrap_err().id,
        "syntax-duplicate-attr"
    );
}

#[test]
fn local_typography_props_share_one_body() {
    let mut failures = Vec::new();
    for (attr, field) in [
        ("font-size", "fontSize"),
        ("font-family", "fontFamily"),
        ("lang", "lang"),
        ("color", "color"),
    ] {
        let source = format!(
            r#"component App:
  view:
    column:
      Label(value="one")
      Label(value="two")
component Label(value: string):
  view:
    audio-panel {attr}=value
"#
        );
        let mut options = contract_lower::LowerOptions::default();
        options.declared_views.insert(
            "audio-panel".into(),
            contract_lower::DeclaredView {
                extension: "local/audio".into(),
                props: [(field.into(), "option<string>".into())].into(),
                ..Default::default()
            },
        );
        let plan =
            lower_options_at_tier(&source, options, contract_lower::ComponentTier::Frames).unwrap();
        if plan.component_defs.len() != 1 || plan.component_uses.len() != 2 {
            failures.push(attr);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn local_required_font_uses_css_name() {
    let errors = package_view(
        "component App:\n  view:\n    audio-panel\n",
        contract_lower::DeclaredView {
            extension: "local/audio".into(),
            props: [("fontSize".into(), "string".into())].into(),
            required: ["fontSize".into()].into(),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(errors[0].message.contains("`font-size`"), "{errors:?}");
}

#[test]
fn local_font_event_keeps_its_name() {
    let source = r#"component App:
  action go:
    copyText("go")
  view:
    audio-panel fontSize=go
"#;
    let plan = package_view(
        source,
        contract_lower::DeclaredView {
            extension: "local/audio".into(),
            events: std::sync::Arc::new([("fontSize".into(), vec![])].into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(plan.view_event(&plan.handlers[0]).unwrap().0, "fontSize");
}
