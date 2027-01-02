use crate::{regressions_tests::fixture, Build, DevSession};

fn site(request: &Build) -> String {
    let files = std::fs::read_dir(&request.out).unwrap();
    let mut text = String::new();
    for path in files.map(|file| file.unwrap().path()) {
        if path.is_file() {
            text.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()));
        }
    }
    text
}

#[test]
fn only_exact_dev_publishes_what_an_open_page_hands_over() {
    let (_temp, mut request) = fixture(
        "component App:\n  state count = 0\n  action add:\n    count = count + 1\n  view:\n    button `${count}` press=add\n",
    );
    for development in [false, true] {
        request.development = development;
        let built = crate::build(&request);
        assert_eq!(built.exit_code, 0, "{:?}", built.findings);
        assert!(!site(&request).contains("exactLive"), "{development}");
        std::fs::remove_dir_all(&request.out).unwrap();
    }
    let (built, _) = DevSession::default().build_observed(&request);
    assert_eq!(built.exit_code, 0, "{:?}", built.findings);
    assert!(site(&request).contains(r#"[["count","#));
}
