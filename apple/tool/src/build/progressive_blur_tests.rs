use super::*;

fn select(view: &str) -> (Vec<PathBuf>, String) {
    let plan = contract::compile(&format!("component App:\n  view:\n    {view}\n")).unwrap();
    let mut sources = Vec::new();
    let hooks = select_opt_in_hosts(
        &plan,
        Path::new("."),
        false,
        false,
        false,
        &mut sources,
        &core_product::Selected::of(&super::super::BuildAction::Link),
    )
    .unwrap();
    let mut links = String::new();
    hooks.emit(&mut links);
    (sources, links)
}

#[test]
fn only_a_progressive_blur_links_its_source() {
    for (material, selected) in [
        (r#""progressive-blur""#, true),
        (r#""thin""#, false),
        (r#""glass""#, false),
    ] {
        let (sources, links) = select(&format!("column backgroundMaterial={material}"));
        let linked = |name: &str| sources.iter().any(|path| path.ends_with(name));
        assert!(linked("glass/GlassHost.swift"), "{material}");
        assert_eq!(
            linked("glass/ProgressiveBlur.swift"),
            selected,
            "{material}"
        );
        assert_eq!(links.contains("ProgressiveBlur."), selected, "{material}");
    }
}

#[test]
fn material_sources_name_no_private_api() {
    for source in [
        include_str!("../../../glass/GlassHost.swift"),
        include_str!("../../../glass/ProgressiveBlur.swift"),
    ] {
        for private in [
            "CAFilter",
            "retliFAC",
            "variableBlur",
            "NSClassFromString",
            "NSSelectorFromString",
            "setValue(",
        ] {
            assert!(!source.contains(private), "{private}");
        }
    }
}
