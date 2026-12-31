//! `share` and the program that links its panel (LLP 1069.003).
use super::*;

/// The ready-made programs link no share panel, so their admission refuses `share` by name.
#[test]
fn only_a_program_with_the_panel_takes_a_share() {
    let plan = |call: &str| {
        let outcome = if call.starts_with("send") {
            "  mutation outcome as shape string\n"
        } else {
            ""
        };
        contract::compile(&format!(
            "component App:\n{outcome}  action go:\n    {call}\n  view:\n    button \"Go\" id=\"card\" press=go\n"
        ))
        .unwrap()
    };
    for call in [
        r#"share(text="Walk")"#,
        r#"share(title="Trip", text="Walk", url="https://example.com", html="<b>Walk</b>")"#,
        r#"send outcome = share(text="Walk")"#,
    ] {
        let message = refused(&plan(call));
        assert_eq!(message.is_empty(), cfg!(feature = "share"), "{message}");
        assert!(message.is_empty() || message.contains("share"), "{message}");
    }
    let preview = refused(&plan(r##"share(text="Walk", preview="#card")"##));
    assert!(preview.contains("share"), "{preview}");
    #[cfg(feature = "share")]
    for (host, runs) in [("ios", false), ("windows", true)] {
        let plan = contract::compile(&format!(
            r##"type Page = {{ platform: string }}
component App:
  resource page = exactPage() as shape Page
  action go:
    if page.platform == "{host}":
      share(text="Walk", preview="#card")
    else:
      share(text="Walk")
  view:
    button "Go" id="card" press=go
"##
        ))
        .unwrap();
        assert_eq!(refused(&plan).contains("`preview=`"), runs, "{host}");
    }
    #[cfg(feature = "share")]
    {
        let mut app = App::default();
        app.grants.push("fs.read app:/data".into());
        app.id = "../another".into();
        let plan = plan(r#"share(files=["app:/data/walk.txt"])"#);
        assert!(admit(&plan, &app).is_err());
        app.id = "org.example.walk".into();
        assert_eq!(admit(&plan, &app).unwrap(), Runner::Standard);
    }
}
