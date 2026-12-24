use exact_js_admit::{Bundle, ModuleOrigin};

fn refused(bundle: Bundle<'_>, src: &str) {
    for origin in [ModuleOrigin::AppAuthored, ModuleOrigin::NodeModules] {
        let report = bundle
            .admit_segment(0..src.len(), origin, Default::default())
            .expect_err(src);
        assert_eq!(report.findings.len(), 1, "{src}");
        assert_eq!(report.findings[0].symbol, "[<dynamic>]", "{src}");
        assert!(report.runtime_keys.is_empty(), "{src}");
    }
}

macro_rules! computed_cases {
    ($($name:ident: $src:literal),+ $(,)?) => {$(
        mod $name {
            use super::*;

            #[test]
            fn strict() {
                refused(Bundle::new($src), $src);
            }

            #[test]
            fn confined() {
                refused(Bundle::confined_stateless($src).unwrap(), $src);
            }
        }
    )+};
}

computed_cases! {
    getter: "({ get [k]() { return 1 } })",
    setter: "({ set [k](v) {} })",
    method: "({ [k]() {} })",
    async_method: "({ async [k]() {} })",
    generator: "({ *[k]() {} })",
    async_generator: "({ async *[k]() {} })",
    static_field: "class C { static [k] = 1 }",
    static_method: "class C { static [k]() {} }",
    instance_field: "class C { [k] = 1 }",
    instance_method: "class C { [k]() {} }",
}
