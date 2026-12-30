//! Style and ARIA values that the engine refuses at launch are refused by the compiler, at the
//! value or the attribute that holds it.

use crate::exact_runner::{DataError, DataSource, Kernel, Runner};
use exact_plan::Value;

struct NoData;

impl DataSource for NoData {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
}

fn starts(src: &str) {
    let plan = contract::compile(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let viewport = Default::default();
    if let Err(e) = Runner::boot(plan, NoData, Kernel::with_monospace(), viewport, "/") {
        panic!("{e:?}\n{src}");
    }
}

/// The id, the line and column, and the message of the refusal.
fn refused(src: &str) -> (String, (u32, u32), String) {
    let e = contract::compile(src).expect_err(src);
    (e.id.to_string(), (e.span.line, e.span.col), e.message)
}

/// The forms that put `value` in a row, each with the place where the value stands.
fn forms(property: &str, value: &str, other: &str) -> Vec<(String, (u32, u32))> {
    let ty = if value.starts_with('"') {
        "string"
    } else {
        "number"
    };
    let lines = [
        format!("      text \"a\" {property}={value}\n"),
        format!("      text \"a\" {property}=(on ? {other} : {value})\n"),
        format!("      text \"a\" {property}=(match word {{ case some(_) => {other}, case none => {value} }})\n"),
        format!("      text \"a\" {property}=(match kind {{ case One => {other}, case Two => {value} }})\n"),
        format!("      G(n={other})\n      G(n={value})\n"),
    ];
    let place = |view: &str| {
        let (before, _) = view.rsplit_once(value).unwrap();
        let line = before.matches('\n').count() as u32 + 8;
        let col = before.rsplit('\n').next().unwrap().len() as u32 + 1;
        (line, col)
    };
    lines
        .iter()
        .map(|view| {
            let src = format!(
                "enum Kind = One | Two\ncomponent App\n  state on = true\n  state kind = Kind.One\n  state word = some(\"x\")\n  view\n    column\n{view}component G\n  props\n    n: {ty}\n  view\n    text \"a\" {property}=n\n"
            );
            (src, place(view))
        })
        .collect()
}

/// The largest value of each range starts, and the next one is refused where it is written.
#[test]
fn a_value_outside_the_engines_range_is_refused_where_it_is_written() {
    let length = "`: this length is at most 33,554,430 pixels";
    let size = "`: a font size is at most 3,355,443 pixels";
    let weight = "`: a weight is a whole number from 1 to 1000";
    for (property, held, refusals, says) in [
        (
            "font-weight",
            &["1", "1000"][..],
            &["0", "1001"][..],
            weight,
        ),
        (
            "font-size",
            &["3355443", "\"3355443px\""],
            &[
                "3355444",
                "100000000",
                "\"3355444px\"",
                "\"300000rem\"",
                "\"calc(3355443px + 1px)\"",
                "\"min(4000000px, 5000000px)\"",
            ],
            size,
        ),
        (
            "row-gap",
            &["33554430", "\"33554430px\""],
            &[
                "33554431",
                "\"33554432px\"",
                "\"3000000rem\"",
                "\"calc(33554430px + 9px)\"",
            ],
            length,
        ),
        ("column-gap", &["33554430"], &["33554431"], length),
        ("gap", &["33554430"], &["33554431"], length),
        ("border-width", &["33554430"], &["33554431"], length),
        (
            "line-height",
            &["\"33554430px\""],
            &["\"33554432px\""],
            length,
        ),
    ] {
        for value in held {
            for (src, _) in forms(property, value, value) {
                starts(&src);
            }
        }
        for value in refusals {
            let other = if value.starts_with('"') {
                "\"2px\""
            } else {
                "2"
            };
            for (src, place) in forms(property, value, other) {
                let (id, at, message) = refused(&src);
                assert_eq!(
                    (id.as_str(), at),
                    ("lower-attr-value", place),
                    "{message}\n{src}"
                );
                assert!(message.contains(says), "{message}\n{src}");
            }
        }
    }
}

#[test]
fn a_z_index_that_is_no_integer_is_refused_at_its_value() {
    for value in ["1.5", "\"top\""] {
        let (id, at, _) = refused(&format!(
            "component App\n  view\n    text \"a\" z-index={value}\n"
        ));
        assert_eq!((id.as_str(), at), ("lower-attr-value", (3, 22)), "{value}");
    }
}

/// `a11y-merge=true` hides the text that its label carries, and still refuses the author's
/// `aria-hidden` as it is refused without the merge.
#[test]
fn a_merged_text_keeps_the_type_of_its_aria_hidden() {
    let app = |merge: &str, hidden: &str| {
        format!(
            "component App\n  state on = true\n  state word = \"true\"\n  state n = 1\n  view\n    column{merge}\n      text \"a\"\n      text \"b\" aria-hidden={hidden}\n"
        )
    };
    for hidden in [
        "(on ? \"true\" : \"false\")",
        "(match some(n) { case some(_) => \"true\", case none => \"false\" })",
        "word",
        "n",
    ] {
        let plain = refused(&app("", hidden));
        assert_eq!((plain.0.as_str(), plain.1), ("lower-attr-type", (8, 16)));
        assert_eq!(refused(&app(" a11y-merge=true", hidden)), plain);
    }
    for hidden in [
        "on",
        "(on ? true : false)",
        "!on",
        "\"true\"",
        "\"false\"",
        "true",
    ] {
        starts(&app("", hidden));
        starts(&app(" a11y-merge=true", hidden));
    }
    let shared = |ty: &str, value: &str| {
        format!(
            "component App\n  state on = true\n  view\n    column a11y-merge=true\n      G(h={value})\n      G(h={value})\ncomponent G\n  props\n    h: {ty}\n  view\n    column\n      text \"a\"\n      text \"b\" aria-hidden=h\n"
        )
    };
    let (id, _, message) = refused(&shared("string", "(on ? \"true\" : \"false\")"));
    assert_eq!(id, "lower-attr-type", "{message}");
    starts(&shared("bool", "on"));
}
