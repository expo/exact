use exact_js_admit::*;

#[test]
fn unpaired_surrogate_escapes_are_admitted_in_strings_alone() {
    for origin in [ModuleOrigin::AppAuthored, ModuleOrigin::NodeModules] {
        let admit = |src: &str| admit_source(src, origin, GrantedCapabilities::default());
        for literal in [
            r#""\uD800""#,
            r#""\uDFFF""#,
            r#""\u{D800}""#,
            r#""\uD800\u0041""#,
            r"`\uDC00${c}\uD800`",
        ] {
            let src = format!("export function f(c) {{ return c >= {literal}; }}");
            let report = admit(&src);
            assert!(report.passed(), "{literal} {origin:?}: {report:?}");
            let report = admit(&format!("{src} eval(\"1\");"));
            assert!(
                !report.passed_after_trap_rewrite(),
                "{literal} hides eval from {origin:?}"
            );
        }
        for malformed in [
            r#"const s = "\u{110000}";"#,
            r#"const s = "\uD800\uZZZZ";"#,
            r"const a\uD800 = 1;",
        ] {
            let report = admit(malformed);
            assert!(
                !report.passed_after_trap_rewrite(),
                "{malformed} {origin:?}: {report:?}"
            );
        }
    }
}
