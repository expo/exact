//! LLP 1116.017: the three forms the compiler accepts, each compiled to the
//! plan of the form it means, byte for byte.

fn same(written: &str, means: &str) {
    let a = contract::compile(written).unwrap_or_else(|e| panic!("{e}\n{written}"));
    let b = contract::compile(means).unwrap_or_else(|e| panic!("{e}\n{means}"));
    assert_eq!(a.encode(), b.encode(), "\n{written}\nis not\n{means}");
}

fn view(lines: &str) -> String {
    let body: String = lines.lines().map(|l| format!("      {l}\n")).collect();
    format!("component App\n  state on = true\n  state busy = false\n  view\n    column\n{body}")
}

#[test]
fn h1_to_h6_are_headings_of_their_level() {
    for level in 1..=6 {
        same(
            &view(&format!("h{level} \"Recipes\" testId=\"title\"")),
            &view(&format!(
                "text \"Recipes\" testId=\"title\" role=\"heading\" aria-level={level}"
            )),
        );
    }
    let e = contract::compile(&view("h2 \"Recipes\" aria-level=3")).unwrap_err();
    assert_eq!(e.id, "syntax-heading-level", "{e}");
}

#[test]
fn a_fn_body_may_start_on_the_next_line() {
    let app = "component App\n  view\n    text (mood(5))\n";
    same(
        &format!("fn mood(n: number) -> string =\n  n >= 4 ? \"Good\" : \"Low\"\n{app}"),
        &format!("fn mood(n: number) -> string = n >= 4 ? \"Good\" : \"Low\"\n{app}"),
    );
    // One expression: a second line at its level is refused.
    let e =
        contract::compile(&format!("fn mood(n: number) -> string =\n  n\n  n\n{app}")).unwrap_err();
    assert_eq!(e.id, "syntax-expected-expression", "{e}");
}

#[test]
fn a_footer_that_chooses_its_text_is_one_text() {
    let list = |footer: &str| {
        let footer: String = footer.lines().map(|l| format!("    {l}\n")).collect();
        view(&format!(
            "list listStyle=\"inset-grouped\"\n  section\n    row\n      text \"x\"\n{footer}"
        ))
    };
    same(
        &list("footer\n  if on\n    text \"On\" testId=\"f\"\n  elif busy\n    text \"Busy\" testId=\"f\"\n  else\n    text \"Off\" testId=\"f\""),
        &list("footer\n  text (on ? \"On\" : busy ? \"Busy\" : \"Off\") testId=\"f\""),
    );
    let headed = |header: &str| {
        let header: String = header.lines().map(|l| format!("    {l}\n")).collect();
        view(&format!(
            "list listStyle=\"inset-grouped\"\n  section\n{header}    row\n      text \"x\"\n"
        ))
    };
    same(
        &headed("header\n  if on\n    text \"On\"\n  else\n    text \"Off\""),
        &headed("header\n  text (on ? \"On\" : \"Off\")"),
    );
    // Each arm keeps its own `testId`, and one without it has none.
    same(
        &list("footer\n  if on\n    text \"On\" testId=\"a\" color=\"red\"\n  elif busy\n    text \"Busy\" color=\"red\"\n  else\n    text \"Off\" color=\"red\" testId=\"b\""),
        &list("footer\n  text (on ? \"On\" : busy ? \"Busy\" : \"Off\") testId=(on ? \"a\" : busy ? \"\" : \"b\") color=\"red\""),
    );
    // A footer that comes and goes stays refused.
    let e = contract::compile(&list("footer\n  if on\n    text \"On\"")).unwrap_err();
    assert_eq!(e.id, "lower-grouped-list", "{e}");
}

/// The refusal names the attribute that keeps the texts apart and points at it.
#[test]
fn a_label_of_texts_that_differ_names_the_attribute() {
    let on = r#"text "On" color="red" opacity=1"#;
    for (off, at, why) in [
        (r#"text "Off" color="red""#, "opacity=1", "not on every"),
        (
            r#"text "Off" color="red" opacity=1 font-weight=700"#,
            "font-weight",
            "not on every",
        ),
        (
            r#"text "Off" color="blue" opacity=1"#,
            "color=\"blue\"",
            "another value",
        ),
        (
            r#"text "Off" color="red" opacity=(busy ? 1 : 0)"#,
            "opacity=(",
            "is computed",
        ),
        (
            r#"text "Off" opacity=1 color="red""#,
            "opacity=1 color",
            "another place",
        ),
    ] {
        for tag in ["header", "footer"] {
            let label = format!(
                "        {tag}\n          if on\n            {on}\n          else\n            {off}\n"
            );
            let row = "        row\n          text \"x\"\n";
            let body = if tag == "header" {
                label + row
            } else {
                row.to_owned() + &label
            };
            let source = format!("component App\n  state on = true\n  state busy = false\n  view\n    list listStyle=\"inset-grouped\"\n      section\n{body}");
            let e = contract::compile(&source).unwrap_err();
            let before = &source[..source.find(at).unwrap()];
            let line = before.lines().count();
            let column = before.lines().last().unwrap().len() + 1;
            assert_eq!(
                (e.span.line as usize, e.span.col as usize),
                (line, column),
                "{off}: {e}"
            );
            let name = at.split(['=', ' ']).next().unwrap();
            assert_eq!(e.id, "lower-grouped-list", "{e}");
            assert!(e.message.starts_with(&format!("`{name}` ")), "{off}: {e}");
            assert!(e.message.contains(why), "{off}: {e}");
            assert!(e.message.contains(&format!("section's `{tag}`")), "{e}");
        }
    }
}

#[test]
fn a_footer_that_chooses_its_text_by_a_match_is_one_text() {
    let list = |footer: &str| {
        let footer: String = footer.lines().map(|l| format!("        {l}\n")).collect();
        format!("component App\n  state who: option<string> = some(\"One\")\n  view\n    list listStyle=\"inset-grouped\"\n      section\n        row\n          text \"x\"\n{footer}")
    };
    same(
        &list("footer\n  match who\n    case some(n)\n      text `Signed in as ${n}` testId=\"f\"\n    case none\n      text \"Signed out\" testId=\"f\""),
        &list("footer\n  text (match who { case some(n) => `Signed in as ${n}`, case none => \"Signed out\" }) testId=\"f\""),
    );
    same(
        &list("footer\n  match who\n    case some(n)\n      text `Signed in as ${n}` testId=`user-${n}`\n    case none\n      text \"Signed out\""),
        &list("footer\n  text (match who { case some(n) => `Signed in as ${n}`, case none => \"Signed out\" }) testId=(match who { case some(n) => `user-${n}`, case none => \"\" })"),
    );
}
