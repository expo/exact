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

#[test]
fn invalid_returned_calculations_point_to_each_binding() {
    let source = r#"fn guarded(a: bool, b: bool, x: number) -> string = a && b ? `calc(50% - ${a}px)` : `calc(25% - ${x}px)`
fn localGuard(x: number, a: bool, b: bool) -> string:
  let y = x == 1
  a && b ? `calc(50% - ${x}px)` : `calc(25% - ${y}px)`
fn matched(x: number, opt: number?) -> string:
  let y = x + 1
  match opt { case some(v) => v > 0 && y > 0 ? `calc(50% - ${v == 1}px)` : "12px", case none => `calc(25% - ${y}px)` }
fn second(n: number, size: string) -> string = size
fn nested(x: number) -> string:
  let first = "10px"
  let size = `calc(50% - ${x == 1}px)`
  size
fn selected(size: string, a: bool, b: bool) -> string = a && b ? size : "10px"
component App:
  state n = 2
  state opt: number? = some(4)
  view:
    column:
      view width=guarded(n > 0, n < 10, n)
      view width=localGuard(n, n > 0, n < 10)
      view width=matched(n, opt)
      view width=second(n, `calc(50% - ${n == 1}px)`)
      view width=nested(n)
      view width=selected(`calc(50% - ${n == 1}px)`, n > 0, n < 10)
"#;
    for host in ["ios", "macos", "android"] {
        let (out, _) = run(
            &format!("exact check {host}"),
            &[("app.contract", source.as_bytes())],
        );
        let sites: Vec<_> = out
            .findings
            .iter()
            .filter(|f| f.actual.as_deref() == Some("style.width") && f.message.contains("calc()"))
            .map(|f| {
                let r = f.range.as_ref().unwrap();
                assert_eq!(&source[r.start..r.end], "width");
                r.line
            })
            .collect();
        assert_eq!(sites, [19, 20, 21, 22, 23, 24], "{host}");
    }
}

#[test]
fn an_unresolved_predicate_does_not_supply_a_length() {
    let source = r#"type Row = { gap: number, msg: string }
component App:
  state rows: Row[2] = [Row(gap=2, msg="Hi")]
  view:
    column:
      for outer in rows key=outer.gap:
        for item in rows.filter(r => r.gap == outer.gap) key=item.gap:
          view width=(item.msg == "calc(2% - 2px)" ? "15px" : "20px")
"#;
    let (out, _) = run("exact check ios", &[("app.contract", source.as_bytes())]);
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
}
