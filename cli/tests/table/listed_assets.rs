//! What a check says of the files under `assets/`, before a build packages them.

use super::run;

fn check(host: &str, source: &str, own: &str, files: &[(&str, &[u8])]) -> Option<String> {
    let manifest = format!(r#"{{"app":{{"id":"org.example.tape","name":"Tape"}}{own}}}"#);
    let mut all = vec![
        ("app.contract", source.as_bytes()),
        ("app.json", manifest.as_bytes()),
    ];
    all.extend(files);
    let out = run(&format!("exact check {host}"), &all).0;
    assert!(out.findings.len() <= 1, "{host}: {:?}", out.findings);
    let finding = out.findings.first();
    finding.map(|finding| finding.message.clone())
}

#[test]
fn a_page_cannot_use_a_file_that_only_another_host_has() {
    let files: &[(&str, &[u8])] = &[("assets/a.png", b"picture")];
    let page = "component App:\n  view:\n    image \"assets/a.png\" alt=\"A\" width=9 height=9\n";
    let words = "component App:\n  view:\n    text \"A\"\n";
    let web = r#","host":{"web":{"assets":["assets/a.png"]}}"#;
    let both = r#","host":{"web":{"assets":["assets/a.png"]},"ios":{"assets":["assets"]}}"#;
    for host in ["ios", "macos", "android"] {
        let refused = check(host, page, web, files).unwrap();
        assert!(
            refused.contains(&format!("`host.{host}.assets`")),
            "{refused}"
        );
        assert_eq!(check(host, words, web, files), None);
    }
    assert_eq!(check("ios", page, both, files), None);
    assert_eq!(check("web", page, web, files), None);
}

/// The refusal comes before the build compiles anything for the Mac.
#[cfg(target_os = "macos")]
#[test]
fn a_mac_build_refuses_such_a_page_as_the_check_does() {
    let manifest = r#"{"app":{"id":"org.example.tape","name":"Tape"},"host":{"web":{"assets":["assets/a.png"]}}}"#;
    let page = "component App:\n  view:\n    image \"assets/a.png\" alt=\"A\" width=9 height=9\n";
    let files: &[(&str, &[u8])] = &[
        ("app.contract", page.as_bytes()),
        ("app.json", manifest.as_bytes()),
        ("assets/a.png", b"picture"),
    ];
    let checked = run("exact check macos", files).0;
    let built = run("exact build macos --unsigned", files).0;
    let said =
        |out: &super::Envelope| (out.findings[0].id.clone(), out.findings[0].message.clone());
    assert_eq!(said(&built), said(&checked));
}
