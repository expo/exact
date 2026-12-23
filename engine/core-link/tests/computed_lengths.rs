//! Which computed lengths a product refuses because it links no reader for them.
use exact_core_plan::AdmissionSite;

fn compile(value: &str, field: &str, state: &str, store: &str) -> exact_plan::Plan {
    contract::compile(&format!(
        r#"component App:
  state n = 0
  state tag = "a"
{state}  action more:
{store}    n = n + 1
    tag = "calc("
  view:
    column {field}={value}:
      button "More" press=more
"#
    ))
    .unwrap()
}

/// The refusals of each host. A generated product must agree with them.
fn refusals(plan: &exact_plan::Plan) -> Vec<String> {
    let mut sites = Vec::new();
    let host = exact_core_plan::AdmissionHost::UIKit;
    let ios = exact_core_link::emit_apple_with_sites(
        plan,
        false,
        false,
        host,
        Some(true),
        false,
        &mut sites,
    );
    let (mac, _) = exact_core_link::appkit_presenter_refusals(plan, false);
    let android: Vec<_> = exact_core_link::android_presenter_refusals(plan).collect();
    for (reported, emitted) in [
        (
            &mac,
            exact_core_link::emit_appkit(plan, false, false, true, true),
        ),
        (&android, exact_core_link::emit_android(plan)),
    ] {
        assert_eq!(reported.is_empty(), emitted.is_ok(), "{emitted:?}");
        assert!(reported
            .iter()
            .flat_map(|refusal| &refusal.sites)
            .eq(&sites));
    }
    assert_eq!(ios.is_ok(), sites.is_empty());
    // An Origin product reads whole calculations with the full style parser.
    assert!(exact_core_link::appkit_presenter_refusals(plan, true)
        .0
        .is_empty());
    exact_core_link::admit_ios(plan, false).unwrap();
    assert!(sites
        .iter()
        .all(|site| matches!(site, AdmissionSite::NodeBinding(..))));
    mac.into_iter().map(|refusal| refusal.message).collect()
}

#[test]
fn a_calculation_without_a_reader_is_refused_at_its_property() {
    let live = "`calc(10vw + ${n}px)`";
    for (field, names) in [
        ("padding-top", "padding-top"),
        ("margin-top", "margin-top"),
        ("max-height", "max-height"),
        ("gap", "column-gap, row-gap"),
    ] {
        for value in [live.into(), format!("(n == 0 ? \"24px\" : {live})")] {
            let [message] = &refusals(&compile(&value, field, "", ""))[..] else {
                panic!("{field}={value}")
            };
            assert!(message.ends_with(&format!("for {names}.")), "{message}");
        }
        let repaired = compile("(n == 0 ? \"24px\" : `${n}px`)", field, "", "");
        assert!(refusals(&repaired).is_empty(), "{field}");
    }
    // Two properties that share their code are both located.
    let plan = compile(
        &format!("{live} padding-bottom={live}"),
        "padding-top",
        "",
        "",
    );
    let (mac, _) = exact_core_link::appkit_presenter_refusals(&plan, false);
    assert_eq!(
        mac.iter().map(|refusal| refusal.sites.len()).sum::<usize>(),
        2
    );
    for value in [
        "`calc(10vw + ${sum([n, 8])}px)`",
        "`${n == 0 ? \"min(\" : \"max(\"}${n}px, 10vw)`",
        "`${n == 0 ? \"min\" : \"max\"}(10vw, 24px)`",
        "`CALC(10vw + ${n}px)`",
        "(n == 0 ? \"calc(10vw + 8px)\" : `calc(10vw + ${n}px)`)",
    ] {
        assert_eq!(
            refusals(&compile(value, "padding-top", "", "")).len(),
            1,
            "{value}"
        );
    }
    // A height links one live pixel term. It has no reader for another unit or for a
    // literal calculation beside a live value.
    for value in [
        "`calc(10vw + ${n}rem)`",
        "`calc(env(viewport-segment-width 1 0, 17px) + ${n}px)`",
        "(n == 0 ? \"max(10vw, 24px)\" : `${n}px`)",
        "(n == 0 ? \"var(--exact-safe-area-inset-top)\" : `${n}px`)",
    ] {
        let plan = compile(value, "height", "", "");
        assert_eq!(refusals(&plan).len(), 1, "{value}");
    }
}

#[test]
fn a_calculation_is_followed_through_the_derive_a_length_returns() {
    let derive = "  derive pad = `calc(10vw + ${n}px)`\n";
    let plan = compile("pad", "padding-top", derive, "");
    assert_eq!(refusals(&plan).len(), 1);
}

#[test]
fn text_that_a_length_does_not_return_is_not_refused() {
    let state = "  state size = \"Auto (default)\"\n";
    let store = "    size = \"12px\"\n";
    for value in [
        "(tag == \"calc(\" ? \"17px\" : `${n}px`)",
        "(`min(${n}px, 1rem)` == tag ? \"17px\" : `${n}px`)",
        "`${tag.includes(\"calc(\") ? n : 16}px`",
        "`${(\"calc(\" + tag).length}px`",
        "(size == \"Auto (default)\" ? \"8px\" : size)",
        "(tag == \"a(b\" ? `${n}px` : \"0px\")",
    ] {
        let plan = compile(value, "padding-top", state, store);
        assert_eq!(refusals(&plan), [""; 0], "{value}");
    }
}

#[test]
fn a_calculation_with_a_reader_stays_linked() {
    for (field, value) in [
        ("height", "`calc(10vw + ${n}px)`"),
        // The reader of the second arm also takes the first.
        (
            "height",
            "(n == 0 ? \"calc(10vw + 8px)\" : `calc(10vw + ${n}px)`)",
        ),
        (
            "height",
            "(n == 0 ? `calc(10vw + ${n}px)` : `calc(20vw - ${n}px)`)",
        ),
        ("padding-top", "(n == 0 ? \"max(10vw, 24px)\" : `${n}px`)"),
        ("padding-top", "(n == 0 ? \"24px\" : \"calc(10vw + 2px)\")"),
        ("font-size", "`min(2rem, clamp(20px, 6vw, ${n}px))`"),
    ] {
        let plan = compile(value, field, "", "");
        assert_eq!(refusals(&plan), [""; 0], "{field}={value}");
    }
}

/// The app decides when a declaration that reads a state value is mounted.
#[test]
fn a_calculation_kept_in_state_is_not_refused() {
    let source = r#"component App:
  state n = 0
  state size = "Auto (default)"
  action more:
    size = size == "9px" ? "env(safe-area-inset-top)" : "9px"
    n = n + 1
  view:
    column:
      if size == "9px":
        column padding-top=size:
          text "Row"
      button "More" press=more
"#;
    let plan = contract::compile(source).unwrap();
    assert_eq!(refusals(&plan), [""; 0]);
}

#[test]
fn a_reader_that_another_node_links_serves_the_same_property() {
    for (field, value, other) in [
        (
            "margin-top",
            "n > 3 ? \"env(safe-area-inset-top)\" : `${n}px`",
            "\"env(safe-area-inset-top)\"",
        ),
        (
            "margin-top",
            "n > 3 ? \"clamp(8px, 3vw, 20px)\" : `${n}px`",
            "size(8, 20)",
        ),
        (
            "padding-top",
            "`calc(10vw + ${n == 0 ? 8 : 16}px)`",
            "(n == 0 ? \"calc(10vw + 8px)\" : \"calc(10vw + 16px)\")",
        ),
        (
            "height",
            "n > 3 ? \"calc(10vw + 8px)\" : `${n}px`",
            "`calc(10vw + ${n}px)`",
        ),
    ] {
        let derive = format!("  derive late = {value}\n");
        let plan = |value: &str| {
            let app = "component App:\n  state n = 0\n";
            let size = "fn size(a: number, b: number) -> string = `clamp(${a}px, 3vw, ${b}px)`\n";
            let source = format!(
                r#"{size}{app}{derive}  action more:
    n = n + 1
  view:
    column:
      button "More" press=more
      column {field}={value}:
        text "Row"
"#
            );
            contract::compile(&source).unwrap()
        };
        assert_eq!(refusals(&plan("late")).len(), 1, "{field}={value}");
        let both = format!("late:\n        text \"Row\"\n      column {field}={other}");
        assert_eq!(refusals(&plan(&both)), [""; 0], "{field}={value}");
    }
}

#[test]
fn a_label_for_an_unmounted_length_is_not_refused() {
    for label in ["Auto (default)", "(none)"] {
        let source = format!(
            r#"component App:
  state n = 0
  derive size = n == 0 ? "{label}" : `${{n}}px`
  action more:
    n = n + 1
  view:
    column:
      if n > 0:
        column padding-top=size:
          text "Row"
      button "More" press=more
"#
        );
        let plan = contract::compile(&source).unwrap();
        assert_eq!(refusals(&plan), [""; 0], "{label}");
    }
}

#[test]
fn an_app_that_reads_its_platform_can_keep_a_calculation_for_the_web() {
    for (field, ty, test, refused) in [
        ("platform", "string", "page.platform == \"web\"", 0),
        ("frozen", "bool", "page.frozen", 1),
    ] {
        let source = format!(
            r#"type Page = {{
  {field}: {ty},
}}
component App:
  state n = 0
  resource page = exactPage() as shape Page
  action more:
    n = n + 1
  view:
    column padding-top=({test} ? `calc(10vw + ${{n}}px)` : `${{n}}px`):
      button "More" press=more
"#
        );
        let plan = contract::compile(&source).unwrap();
        assert_eq!(refusals(&plan).len(), refused, "{field}");
    }
}

/// A closed choice clears a declaration it cannot parse and reports it at run time.
#[test]
fn a_closed_choice_keeps_its_invalid_alternative() {
    let derive = "  derive pad = n == 0 ? \"24px\" : \"calc(10vw+8px)\"\n";
    let plan = compile("pad", "padding-top", derive, "");
    assert_eq!(refusals(&plan), [""; 0]);
}
