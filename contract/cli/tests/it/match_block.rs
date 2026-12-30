//! An indented `match` expression ends the line that it is on, as its braced form does.
use contract::compile;

const CASES: &str = "match kind:\n  \"a\": \"Alpha\"\n  \"b\": \"Beta\"";
const BRACED: &str = "match kind { case \"a\" => \"Alpha\", case \"b\" => \"Beta\" }";

/// `VALUE` in `source` as `value`, whose later lines go below the line that it is on.
fn with(source: &str, value: &str) -> String {
    let line = source.lines().find(|line| line.contains("VALUE")).unwrap();
    let indent = " ".repeat(line.len() - line.trim_start().len());
    source.replace("VALUE", &value.replace('\n', &format!("\n{indent}")))
}

fn app(members: &str, shown: &str) -> String {
    format!("enum Kind = \"a\" | \"b\"\n{members}  view:\n    button {shown} press=go\n")
}

#[test]
fn an_indented_match_is_a_value_wherever_it_ends_the_line() {
    let root = "component App:\n  state kind: Kind = \"a\"\n  state shown = \"\"\n  action go:\n    kind = \"b\"\n";
    let places = [
        app(&format!("fn label(kind: Kind) -> string = VALUE\n{root}"), "label(kind)"),
        app(&format!("fn label(kind: Kind) -> string:\n  let name = VALUE\n  [name, \"!\"].join(\"\")\n{root}"), "label(kind)"),
        app(&format!("{root}  derive label = VALUE\n"), "label"),
        app(&root.replace("shown = \"\"", "shown = VALUE"), "shown"),
        app(&root.replace("\n    kind = \"b\"", "\n    shown = VALUE\n    kind = \"b\""), "shown"),
    ];
    for source in places {
        let plan = |value| {
            let source = with(&source, value);
            compile(&source)
                .unwrap_or_else(|e| panic!("{e}\n{source}"))
                .encode()
        };
        let braced = plan(BRACED);
        assert_eq!(plan(CASES), braced, "{source}");
        let below = CASES.replace(": \"", ":\n    \"");
        assert_eq!(plan(&below), braced, "{below}\n{source}");
    }
}

#[test]
fn a_case_can_hold_another_match_or_a_block() {
    let value = "match kind:\n  \"a\": match kind:\n    \"a\": \"Alpha\"\n    \"b\": \"no\"\n  \"b\":\n    if kind == \"b\":\n      \"Beta\"\n    else:\n      \"no\"";
    let source = with(
        "enum Kind = \"a\" | \"b\"\ncomponent App:\n  state kind: Kind = \"a\"\n  derive label = VALUE\n  view:\n    text label\n",
        value,
    );
    compile(&source).unwrap_or_else(|e| panic!("{e}\n{source}"));
    let formatted = contract_syntax::fmt_slate::format_slate(&source).unwrap();
    assert_eq!(formatted, source);
}
