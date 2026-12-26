//! An image without a text alternative and a dialog without a name, on every host
//! (LLP 1172.024 V11).

use super::{finding, run};
use exact_diag::Severity;

const APP: &str = r#"component App:
  view:
    column:
      Photo()
      button aria-label="Open":
        Photo()
      dialog id="settings":
        h2 "Settings"
component Photo():
  view:
    image "https://example.com/harbour.png" width=48 height=48
"#;

#[test]
fn the_web_refuses_what_every_other_check_and_build_warns_about() {
    let files: &[(&str, &[u8])] = &[
        ("app.contract", APP.as_bytes()),
        (
            "app.json",
            br#"{"app": {"id": "dev.exact.fixture.harbour", "name": "Harbour", "version": "1"}}"#,
        ),
    ];
    let mut said = Vec::new();
    for command in [
        "exact check",
        "exact check ios",
        "exact check macos",
        "exact check android",
        "exact check linux",
        "exact check windows",
        "exact check web",
    ] {
        let (out, _scratch) = run(command, files);
        let web = command.ends_with("web");
        assert_eq!(
            out.exit_code,
            i32::from(web),
            "{command}: {:?}",
            out.findings
        );
        let mut found: Vec<_> = out.findings.iter().collect();
        found.sort_by_key(|d| d.range.as_ref().map(|r| r.line));
        let severity = if web {
            Severity::Error
        } else {
            Severity::Warning
        };
        assert!(
            found.iter().all(|d| d.severity == severity),
            "{command}: {found:?}"
        );
        let site = |r: &exact_diag::Range| (r.file.clone(), r.line, r.column);
        let sites: Vec<_> = (found.iter())
            .map(|d| {
                let related: Vec<_> = d.related.iter().map(|r| site(&r.range)).collect();
                (d.range.as_ref().map(site), related)
            })
            .collect();
        if said.is_empty() {
            let call = ("app.contract".to_owned(), 4, 7);
            assert_eq!(sites.len(), 2, "{found:?}");
            assert_eq!(sites[1].1, [call]);
            said = sites;
        } else {
            assert_eq!(sites, said, "{command}");
        }
        let words: Vec<_> = (found.iter().flat_map(|d| &d.fixes))
            .map(|fix| fix.title.as_str())
            .chain(found.iter().map(|d| d.message.as_str()))
            .collect();
        for fix in [r#"`alt="…"`"#, r#"aria-labelledby="dialog-title""#] {
            assert!(
                words.iter().any(|said| said.contains(fix)),
                "{command}: {words:?}"
            );
        }
    }
    for command in [
        "exact build ios --plan",
        "exact build linux --plan",
        "exact build windows --plan",
        "exact build android --plan",
    ] {
        let (out, _scratch) = run(command, files);
        for id in ["[lower-image-unnamed]", "[lower-dialog-unnamed]"] {
            assert!(finding(&out, id).is_some(), "{command}: {:?}", out.findings);
        }
        assert!(out.findings.iter().all(|d| d.severity == Severity::Warning));
    }
}
