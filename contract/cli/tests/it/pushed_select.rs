//! A `select` can ask for its options as a page of the navigation stack (LLP 1172.007 E4).

use exact_core_plan::pushes_select;

const SETTINGS: &str = r#"routes nav:
  home "/"

component App:
  state voice = "Alto"
  view:
    main navigationKey=`${top(nav).id}` navigationBack="back" position="absolute" inset=0:
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` position="absolute" inset=0:
          select bind=voice navigationPresentation="push" aria-label="Voice":
            option "Alto" value="Alto"
            option "Bass" value="Bass"
"#;

#[test]
fn only_the_ios_plan_asks_for_the_page() {
    let path = std::path::Path::new("app.contract");
    let mut session = contract::CompileSession::new();
    for asks in [true, false] {
        let source = match asks {
            true => SETTINGS.to_owned(),
            false => SETTINGS.replace(r#" navigationPresentation="push""#, ""),
        };
        session.set_contract_overlay(path, source.as_str());
        for host in ["ios", "macos", "linux", "windows"] {
            let checked = session.check_target(path, Some(host), &mut Default::default());
            let Ok(contract::PortCompiled::Ordinary(plan, _)) = checked else {
                panic!("{host} refuses the app")
            };
            assert_eq!(pushes_select(&plan), asks && host == "ios", "{host}");
        }
        assert!(!pushes_select(&contract::compile(&source).unwrap()));
    }
}

#[test]
fn a_select_asks_for_nothing_but_the_page() {
    for (from, to, named) in [
        (r#"="push""#, r#"="modal""#, "is `\"push\"`"),
        (
            r#"="push""#,
            r#"=(voice == "Alto" ? "push" : "")"#,
            "is `\"push\"`",
        ),
        (
            r#"="push""#,
            r#"="push" toolbarPlacement="-exact-search-scopes""#,
            "shows its options as segments",
        ),
        (
            r#"position="absolute" inset=0:
          select"#,
            r#"position="absolute" inset=0:
          button "Other" navigationPresentation="push"
          select"#,
            "navigationKey",
        ),
    ] {
        assert!(SETTINGS.contains(from));
        let error = contract::compile(&SETTINGS.replace(from, to))
            .unwrap_err()
            .to_string();
        assert!(error.contains(named), "{to}: {error}");
    }
}
