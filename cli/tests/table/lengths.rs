use super::{finding, finding_sites, run};

#[test]
fn native_checks_locate_unlinked_box_calculations_and_accept_the_repair() {
    for (property, expression, repair, hint) in [
        ("width", "min(${n}px, 0)", "min(${n}px, 0px)", "0px"),
        ("left", "calc(${a}% - ${n}px)", "calc(50% - ${n}px)", "one"),
        (
            "top",
            "calc(50% - ${n == 2}px)",
            "calc(50% - ${n}px)",
            "numeric",
        ),
        (
            "height",
            "calc(${a}% - ${(n == 2 ? 8 : 10)}px)",
            "calc(50% - ${(n == 2 ? 8 : 10)}px)",
            "one",
        ),
        ("max-height", "max(1rem, ${n}em)", "max(1rem, ${n}px)", "px"),
    ] {
        let source = format!("component App:\n  state a = 50\n  state n = 2\n  view:\n    view position=\"absolute\" {property}=`{expression}`\n");
        for host in ["ios", "macos", "android"] {
            let command = format!("exact check {host}");
            let check = |s: &str| run(&command, &[("app.contract", s.as_bytes())]).0;
            let out = check(&source);
            assert_eq!(out.exit_code, 1, "{host} {expression}");
            let key = format!("style.{property}");
            assert_eq!(finding_sites(&out, &key), [("app.contract", 5)]);
            let problem = finding(&out, &key).unwrap();
            assert!(problem
                .message
                .contains(expression.split_once('(').unwrap().0));
            assert!(problem.expected.as_deref().unwrap().contains(hint));
            let fixed = check(&source.replace(expression, repair));
            assert_eq!(fixed.exit_code, 0, "{:?}", fixed.findings);
        }
    }
}

#[test]
fn account_collections_report_each_bad_length_at_its_binding() {
    let source = include_str!("../../../contract/tests/fixtures/account/app.contract").replace(
        "  view:\n    column:",
        "  state size = 2\n  view:\n    column:\n      view width=`min(${size}px, 0)` height=`calc(${size}% - ${size}px)`",
    );
    let manifest = include_bytes!("../../../contract/tests/fixtures/account/app.json");
    for host in ["ios", "macos"] {
        let (out, _) = run(
            &format!("exact check {host}"),
            &[("app.contract", source.as_bytes()), ("app.json", manifest)],
        );
        for key in ["style.width", "style.height"] {
            assert_eq!(
                finding_sites(&out, key),
                [("app.contract", 43)],
                "{host} {key}"
            );
        }
    }
}
