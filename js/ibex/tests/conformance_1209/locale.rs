use super::*;

#[cfg(apple_locale)]
#[test]
fn locale_reaches_every_native_realm() {
    let module = compile_module(
        "picker.js",
        r#"
        export function check() {
            const results = ["ja", "en-GB", "zh-Hant", "sr-Latn", "pt"].map(tag => {
                const l = new Intl.Locale(tag).maximize()
                return [l.language, l.script, l.region].join("-") + ":" + l.minimize()
            })
            const l = new Intl.Locale("EN-lATn-gb")
            results.push(l.baseName, l.toString(), new Intl.Locale("iw").language)
            for (const invalid of ["", "en_US", "en--GB", "abcd", "bad-tag", "en-x"]) {
                try { new Intl.Locale(invalid); return invalid }
                catch (e) { if (!(e instanceof RangeError)) return "wrong error" }
            }
            return results.join("|")
        }
        "#,
    )
    .unwrap();
    let expected = Value::str("ja-Jpan-JP:ja|en-Latn-GB:en-GB|zh-Hant-TW:zh-TW|sr-Latn-RS:sr-Latn|pt-Latn-BR:pt|en-Latn-GB|en-Latn-GB|he");
    each_native_realm(&module, |call| {
        for _ in 0..2 {
            assert_eq!(call("check").unwrap(), expected);
        }
    });
    check_restored(&module, expected);
}

#[cfg(apple_locale)]
fn check_restored(module: &CompiledModule, expected: Value) {
    let mut engine = IbexEngine::new(EngineConfig::default()).unwrap();
    for _ in 0..2 {
        let outcome = engine.call_stateless(module, "check", &[], None).unwrap();
        assert!(engine.last_used_template());
        assert_eq!(Value::from_bytes(&outcome.value_bytes).unwrap(), expected);
        assert!(engine.release_idle_vm());
    }
}

#[test]
fn locale_links_require_the_global_and_constructor() {
    let selected = |body| {
        !fixed_links(body, StatelessGrants::CLOCK).contains(exact_plan::code_links::NO_LOCALE)
    };
    assert!(!selected("return text.trim()"));
    assert!(!selected("return typeof Intl"));
    assert!(!selected("return text.Locale"));
    assert!(selected("return new Intl.Locale(text).language"));
    assert!(selected(
        "return new Intl['Locale'](text).maximize().region"
    ));
}

#[cfg(apple_locale)]
#[test]
fn locale_keeps_web_prototypes() {
    let module = compile_module(
        "params.js",
        r#"
        export function check() {
            if (new AbortController().signal.aborted) return "aborted"
            const language = new Intl.Locale("ja").language
            const params = new URLSearchParams("lang=" + language)
            const url = new URL("https://example.test/?" + params)
            const headers = new Headers()
            headers.set("Language", url.searchParams.get("lang"))
            return new TextDecoder().decode(new TextEncoder().encode(headers.get("Language")))
        }
    "#,
    )
    .unwrap();
    each_native_realm(&module, |call| {
        assert_eq!(call("check").unwrap(), Value::str("ja"));
    });
    check_restored(&module, Value::str("ja"));
}

#[cfg(apple_locale)]
#[test]
fn locale_canonicalizes_and_copies_explicit_subtags() {
    let module = compile_module("tags.js", r#"
        export function check() {
            return ["en-u-ca", "en-u-ca-true-foo", "en-u-ca-gregory", "en-Latn-US", "zh-TW", "iw"].map(tag => {
                const l = new Intl.Locale(new Intl.Locale(tag))
                return [l.toString(), l.script, l.region].join("/")
            }).join("|")
        }
    "#).unwrap();
    each_native_realm(&module, |call| {
        assert_eq!(
            call("check").unwrap(),
            Value::str(
                "en-u-ca//|en-u-ca-true-foo//|en-u-ca-gregory//|en-Latn-US/Latn/US|zh-TW//TW|he//"
            )
        );
    });
}

#[cfg(apple_locale)]
#[test]
fn locale_refuses_unsupported_options() {
    let module = compile_module(
        "options.js",
        r#"
        export function check() {
            try { new Intl.Locale(Symbol()); return "symbol" }
            catch (e) { if (!(e instanceof TypeError)) return "wrong type" }
            try { return String(new Intl.Locale("en", {region: "GB"})) }
            catch (e) { if (!(e instanceof TypeError)) return "wrong options error" }
            return new Intl.Locale("en-GB", undefined).region
        }
    "#,
    )
    .unwrap();
    each_native_realm(&module, |call| {
        assert_eq!(call("check").unwrap(), Value::str("GB"));
    });
}

#[cfg(all(feature = "intl", apple_locale))]
#[test]
fn locale_and_postcard_formatters_share_intl() {
    use exact_js_intl_pack::{pack_base, PackFilter};
    let blob = pack_base(&PackFilter {
        locales: Some(&["en"]),
        calendars: Some(&["gregory"]),
    })
    .unwrap();
    let mut engine = IbexEngine::new(EngineConfig::default())
        .unwrap()
        .with_intl_postcard(&blob)
        .unwrap();
    for init in ["", "const n = new Intl.NumberFormat('en');"] {
        let source = format!(
            r#"
            {init}
            export function check() {{
                const l = new Intl.Locale("en").maximize()
                return l.region + new Intl.NumberFormat(l.language).format(42)
            }}
        "#
        );
        let module = compile_module("formats.js", &source).unwrap();
        for _ in 0..2 {
            let outcome = engine.call_stateless(&module, "check", &[], None).unwrap();
            assert_eq!(
                Value::from_bytes(&outcome.value_bytes).unwrap(),
                Value::str("US42")
            );
            assert_eq!(engine.last_used_template(), init.is_empty());
            engine.release_idle_vm();
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) fn check_fixed_product(linked: bool) {
    assert_eq!(cfg!(apple_locale), linked);
    let module = compile_module(
        "type.js",
        "export function check() { return typeof Intl === 'undefined' ? '' : new Intl.Locale('ja').maximize().region; }",
    ).unwrap();
    each_native_realm(&module, |call| {
        assert_eq!(
            call("check").unwrap(),
            Value::str(if linked { "JP" } else { "" })
        );
    });
}
