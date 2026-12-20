#[test]
fn localized_texts_publish_the_base_table_inline_and_each_other_as_an_asset() {
    let app = crate::expr_tests::repository().join("apps/web-fixture/texts");
    let source = std::fs::read_to_string(app.join("app.contract")).unwrap();
    for route in ["", crate::expr_tests::days::BUILD_ROUTE] {
        let source = format!("{route}{source}");
        let (_temp, mut request) = crate::regressions_tests::fixture(&source);
        request.development = false;
        let strings = request.app.join("strings");
        std::fs::create_dir(&strings).unwrap();
        for locale in ["en", "de", "de-AT"] {
            let table = app.join(format!("strings/{locale}.json"));
            std::fs::copy(table, strings.join(format!("{locale}.json"))).unwrap();
        }
        let result = crate::build(&request);
        assert_eq!(
            result.verdict,
            exact_op::Verdict::Pass,
            "{:?}",
            result.findings
        );
        let html = std::fs::read_to_string(request.out.join("index.html")).unwrap();
        assert!(
            html.contains(r#"{"add":"Add","count":"{n} items"}"#),
            "{html}"
        );
        assert!(!html.contains("Dinge") && !html.contains("Sachen"));
        assert!(!html.contains("localStorage") && !html.contains("setLocale"));
        let asset = |locale| {
            std::fs::read_to_string(request.out.join(format!("exact-texts/{locale}.json")))
        };
        assert_eq!(
            asset("de").unwrap(),
            r#"{"add":"Mehr","count":"{n} Dinge"}"#
        );
        assert_eq!(asset("de-AT").unwrap(), r#"{"count":"{n} Sachen"}"#);
        assert!(asset("en").is_err());
    }
}
