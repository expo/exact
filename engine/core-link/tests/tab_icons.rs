#[test]
fn native_tabs_accept_bundled_png_icons() {
    let source = r#"routes nav
  tab home "/"
  tab saved "/saved"
component App
  action pick(name: string)
    nav = select(nav, name)
  view
    row role="tablist"
      button role="tab" press=pick("home")
        image "symbol:house" alt=""
        text "Home"
      button role="tab" press=pick("saved")
        image "symbol:star" alt=""
        text "Saved"
"#;
    let mixed = contract::compile(&source.replace("tablist", "Tablist")).unwrap();
    assert!(!exact_core_link::native_tabs(&mixed, true).bar);
    let rail = "tablist\" aria-orientation=\"vertical";
    let rail = contract::compile(&source.replace("tablist", rail)).unwrap();
    assert!(!exact_core_link::plan_uses_native_tab_bar(&rail));
    for (icon, native) in [
        ("symbol:house", true),
        ("assets/icons/home.png", true),
        ("assets/icons/home.jpg", false),
        ("assets/../home.png", false),
        ("https://example.org/home.png?v=4&s=64", true),
        ("http://example.org/home.png", false),
    ] {
        let plan = contract::compile(&source.replace("symbol:house", icon)).unwrap();
        let tabs = exact_core_link::native_tabs(&plan, true);
        assert_eq!(tabs.bar, native, "{icon}");
        assert_eq!(tabs.remote_icons, icon.starts_with("https:"));
        let local = exact_core_link::plan_uses_native_tab_bar(&plan);
        assert_eq!(local, native && !tabs.remote_icons);
    }
    for (icon, remote) in [
        ("\"symbol:house.fill\"", false),
        ("\"https://example.org/me.png\"", true),
        ("nav.tab", true),
    ] {
        let icon = format!("(nav.tab == \"home\" ? {icon} : \"symbol:house\")");
        let plan = contract::compile(&source.replace("\"symbol:house\"", &icon)).unwrap();
        let tabs = exact_core_link::native_tabs(&plan, true);
        assert!(tabs.bar && exact_core_link::plan_uses_native_tab_bar(&plan));
        assert_eq!(tabs.remote_icons, remote, "{icon}");
    }
}
