use exact_js_admit::{Bundle, GrantedCapabilities, ModuleOrigin::*};

#[test]
fn method_and_field_keys_keep_shared_admission() {
    for src in [
        r#"({ [flag ? "start" : "stop"]() {} })"#,
        "({ [n - 1]() {} })",
        "({ [Symbol.iterator]() {} })",
        "class C { [k] = 1 }",
        "class C { [k]() {} }",
    ] {
        for origin in [AppAuthored, NodeModules] {
            for bundle in [Bundle::new(src), Bundle::confined_stateless(src).unwrap()] {
                let result = bundle.admit_segment(0..src.len(), origin, Default::default());
                assert!(result.is_ok(), "{src} {origin:?} {result:?}");
            }
        }
    }
}

#[test]
fn app_uses_shared_diagnostics() {
    for src in ["x[k]", "({[k]:v})", "o.constructor", "o[k].constructor"] {
        let check = |b: Bundle<'_>| {
            b.admit_segment(0..src.len(), AppAuthored, Default::default())
                .unwrap_err()
        };
        assert_eq!(
            check(Bundle::new(src)),
            check(Bundle::confined_stateless(src).unwrap())
        );
    }
}

#[test]
fn key_lists_require_a_locale_provider() {
    let grants = GrantedCapabilities {
        clock: true,
        ..Default::default()
    };
    for src in [
        r#"const methods = ["toLocaleDateString", "toLocaleTimeString"]; new Date(ms)[methods[i]]("fr-FR")"#,
        r#"var methods = ["toString", "toLocaleDateString"]; new Date(ms)[methods[i]]("fr-FR")"#,
        r#"n[["toString", "toLocaleString"][i]]()"#,
    ] {
        let bundle = Bundle::confined_stateless(src).unwrap();
        assert!(bundle
            .admit_segment(0..src.len(), AppAuthored, grants)
            .is_err());
        bundle
            .admit_segment(0..src.len(), NodeModules, grants)
            .unwrap();
        let finding = bundle.intl().1.expect(src);
        assert!(finding.symbol.starts_with("toLocale"), "{finding:?}");
        assert!(finding.reason.contains("formatDate"));
    }
}
