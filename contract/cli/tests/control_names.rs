//! A control without a name, or `press` on a non-control, does not compile, and the
//! diagnostic names the fix (LLP 1172.024 V11). Each refused case is a seeded fault the
//! check must refuse; each accepted one, a name it must see.
use std::path::Path;

/// `body`, indented under a column in an app with a string, a flag and an action to bind.
fn app(body: &str) -> String {
    let body: String = body.lines().map(|l| format!("      {l}\n")).collect();
    format!("component App\n  state q = \"x\"\n  state on = false\n  action go\n    q = \"y\"\n  view\n    column\n{body}")
}

const REFUSED: &[(&str, &str)] = &[
    (
        "lower-control-unnamed",
        "button press=go\n  row\n    view width=10 height=10 background-color=\"red\"",
    ),
    (
        "lower-control-image-unnamed",
        "button press=go\n  svg viewBox=\"0 0 10 10\" width=10 height=10\n    circle cx=5 cy=5 r=4",
    ),
    (
        "lower-control-image-unnamed",
        "button press=go\n  if on\n    image \"symbol:add\"",
    ),
    (
        "lower-control-unnamed",
        "button press=go width=20 height=20",
    ),
    ("lower-control-unnamed", "button press=go\n  text \"\""),
    (
        "lower-control-unnamed",
        "button press=go aria-label=\"\"\n  view width=20 height=20",
    ),
    ("lower-control-unnamed", "input value=q"),
    (
        "lower-control-unnamed",
        "input value=q placeholder=\"Search\"",
    ),
    ("lower-control-unnamed", "input type=\"email\" value=q"),
    ("lower-control-unnamed", "textarea value=q"),
    (
        "lower-control-unnamed",
        "select value=q\n  option \"One\" value=\"x\"",
    ),
    (
        "lower-control-unnamed",
        "input type=\"checkbox\" checked=on",
    ),
    (
        "lower-control-unnamed",
        "input type=\"radio\" name=\"g\" checked=on",
    ),
    ("lower-control-unnamed", "input type=\"range\" value=\"1\""),
    ("lower-control-unnamed", "input type=\"date\" value=q"),
    ("lower-control-unnamed", "input type=\"file\""),
    (
        "lower-control-unnamed",
        "select value=q aria-label=\"Size\"\n  option \"\" value=\"x\"",
    ),
    (
        "lower-control-unnamed",
        "select value=q aria-label=\"Size\"\n  option \"\" value=\"x\" aria-label=\"Small\"",
    ),
    (
        "lower-control-unnamed",
        "link href=\"/\" width=20 height=20",
    ),
    (
        "lower-control-unnamed",
        "view role=\"tab\" width=20 height=20",
    ),
    (
        "lower-control-image-unnamed",
        "button press=go\n  image \"symbol:add\"",
    ),
    (
        "lower-control-image-unnamed",
        "button press=go\n  image \"symbol:add\" alt=\"\"",
    ),
    (
        "lower-press-not-control",
        "column press=go\n  text \"Open\"",
    ),
    ("lower-press-not-control", "text \"▸\" press=go"),
    (
        "lower-press-not-control",
        "text \"▸\" aria-hidden=on press=go",
    ),
    (
        "lower-press-not-control",
        "text \"▸\" role=\"none\" press=go",
    ),
    (
        "lower-press-not-control",
        "text \"Open\" role=(on ? \"\" : \"none\") press=go",
    ),
    ("lower-control-unnamed", "row role=\"row\" press=go"),
    ("lower-press-not-control", "input type=\"hidden\" press=go"),
    ("lower-press-not-control", "svg width=10 height=10 press=go"),
    (
        "lower-press-not-control",
        "svg width=10 height=10\n  g press=go\n    circle r=3",
    ),
    (
        "lower-press-not-control",
        "svg width=10 height=10\n  circle r=3 press=go",
    ),
];

const ACCEPTED: &[&str] = &[
    "button \"Save\" press=go",
    "button press=go\n  text \"Save\"",
    "button press=go\n  row\n    image \"symbol:add\"\n    text \"Add\"",
    "button press=go aria-label=\"Add\"\n  image \"symbol:add\"",
    "button press=go\n  image \"symbol:add\" alt=\"Add\"",
    "button press=go\n  text q",
    "button press=go aria-label=q width=20 height=20",
    "button press=go aria-hidden=true width=20 height=20",
    "text \"Email\" id=\"email\"\ninput value=q aria-labelledby=\"email\"",
    "input value=q aria-label=\"Search\"",
    "input type=\"hidden\" value=q",
    "textarea value=q aria-label=\"Notes\"",
    "select value=q aria-label=\"Size\"\n  option \"One\" value=\"x\"",
    "select value=q aria-label=\"Size\"\n  option \"S\" value=\"x\" aria-label=\"Small\"",
    "input type=\"checkbox\" checked=on aria-label=\"Done\"",
    "input type=\"range\" value=\"1\" aria-label=\"Volume\"",
    "input type=\"file\" aria-label=\"Attachment\"",
    "link href=\"/\"\n  text \"Home\"",
    "column role=\"button\" press=go\n  text \"Open\"",
    "row role=\"row\"",
    "row role=\"row\" press=go\n  text \"Open\"",
    "text \"▸\" aria-hidden=true press=go",
    r#"text "▸" aria-hidden="true" press=go"#,
    "text \"Open\" role=q press=go",
    "box role=(on ? \"option\" : \"treeitem\") press=go\n  text \"Open\"",
    "text \"Open\" role=(on ? q : (on ? \"\" : \"none\")) press=go",
    "button press=go aria-label=\"Draw\"\n  svg width=10 height=10\n    circle r=3 pointer-events=\"stroke\"",
];

#[test]
fn every_unnamed_control_is_refused_by_its_reason_and_every_name_is_seen() {
    let mut failures = Vec::new();
    for (id, body) in REFUSED {
        match contract::compile(&app(body)) {
            Err(e) if e.id == *id && !e.is_warning() => {
                assert!(
                    e.message.contains("aria-label") || e.message.contains("`button`"),
                    "{e}"
                );
            }
            other => failures.push(format!("expected {id} for {body:?}: {:?}", other.err())),
        }
    }
    for body in ACCEPTED {
        if let Err(e) = contract::compile(&app(body)) {
            failures.push(format!("expected {body:?} to compile: {e}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!((REFUSED.len(), ACCEPTED.len()), (32, 27));
}

#[test]
fn a_shared_component_can_supply_the_visible_title_of_a_range() {
    for uses in [7, 8] {
        let rows = "      row:\n        Caption()\n".repeat(uses - 1);
        let source = format!(
            r#"component App:
  view:
    column:
{rows}      label:
        row:
          Caption()
        input type="range" value="50"
component Caption:
  view:
    text "Volume"
"#
        );
        contract::compile(&source).unwrap();
        let hidden = source.replace("text \"Volume\"", "text \"Volume\" aria-hidden=true");
        assert!(contract::compile(&hidden).is_err(), "{uses}");
    }
}

#[test]
fn a_caption_inherits_the_colour_where_its_slot_is_drawn() {
    for uses in [7, 8] {
        let calls = "      Wrap():\n        text \"Other\"\n".repeat(uses - 1);
        for (outer, inner, valid) in [("transparent", "red", true), ("red", "transparent", false)] {
            let caption = format!(
                r#"label:
        row aria-hidden=true color="{outer}":
          Wrap():
            text "Volume"
        input type="range" value="50" aria-label="Volume""#
            );
            let entire = format!(
                r#"row color="{outer}":
        Wrap():
          label:
            text "Volume" aria-hidden=true
            input type="range" value="50" aria-label="Volume""#
            );
            for body in [caption, entire] {
                let source = format!(
                    r#"component App:
  view:
    column:
{calls}      {body}
component Wrap:
  slot
  view:
    row color="{inner}":
      children
"#
                );
                assert_eq!(contract::compile(&source).is_ok(), valid, "{source}");
            }
        }
    }
}

#[test]
fn a_range_that_names_itself_still_needs_a_caption_in_its_label() {
    for sibling in ["\"\"", "\"  \"", "``"] {
        let body = format!("label\n  text \"Volume\" aria-hidden=true\n  text {sibling}\n  input type=\"range\" value=\"50\" aria-label=\"Volume\"");
        contract::compile(&app(&body)).unwrap();
        let unnamed = body.replace("aria-label=\"Volume\"", "aria-label=\"\"");
        assert!(contract::compile(&app(&unnamed)).is_err());
    }
    for caption in ["\"\"", "``", "`  `", "`${\"\"}`"] {
        let label = format!("label\n  text {caption} aria-hidden=true\n  input type=\"range\" value=\"50\" aria-label=\"Volume\"");
        assert!(contract::compile(&app(&label)).is_err(), "{label}");
    }
    let check = |row: &str, text: &str| {
        contract::compile(&app(&format!(
            "label\n  row {row}\n    text \"Volume\" aria-hidden=true {text}\n  input type=\"range\" value=\"50\" aria-label=\"Volume\""
        )))
    };
    check("opacity=0.5", "font-size=15").unwrap();
    check("color=\"transparent\"", "color=\"#ff000080\"").unwrap();
    for reset in [
        "none",
        "\"\"",
        "\"unset\"",
        "\"inherit\"",
        "\"currentColor\"",
    ] {
        let ink = format!("color={reset}");
        assert!(check("color=\"transparent\"", &ink).is_err(), "{reset}");
    }
    for (outer, label) in [("", "color=\"transparent\""), ("color=\"transparent\"", "")] {
        let body = format!("column {outer}\n  label {label}\n    text \"Volume\" aria-hidden=true\n    input type=\"range\" value=\"50\" aria-label=\"Volume\"");
        assert!(contract::compile(&app(&body)).is_err(), "{body}");
        let restored = body.replace("aria-hidden=true", "aria-hidden=true color=\"red\"");
        contract::compile(&app(&restored)).unwrap();
    }
    for style in [
        "opacity=0",
        "visibility=\"hidden\"",
        "scale=0",
        "height=0",
        "color=\"transparent\"",
        "color=\"#00000000\"",
    ] {
        assert!(check("", style).is_err(), "text {style}");
        assert!(check(style, "").is_err(), "row {style}");
    }
}

#[test]
fn a_hidden_caption_leaves_the_name_to_the_control() {
    let source = |name: &str| {
        format!(
            r#"component App:
  view:
    column:
      Level(name="Volume")
      Level(name="{name}")
component Level(name: string):
  view:
    label:
      row aria-hidden=true:
        text "Level"
        text "50"
      input type="range" value="50" aria-label=name
"#
        )
    };
    contract::compile(&source("Balance")).unwrap();
    for blank in ["", "   "] {
        for name in [
            "aria-label=name",
            r#"aria-label=name aria-labelledby="missing""#,
        ] {
            let error = contract::compile(&source(blank).replace("aria-label=name", name))
                .err()
                .expect("a hidden caption needs a nonblank aria-label");
            assert_eq!(error.id, "lower-control-unnamed", "{error}");
        }
    }
    for body in [
        "text \"Level\" aria-hidden=true\ninput value=q placeholder=\"Name\"",
        "text \"Level\" aria-hidden=true",
        "input value=q aria-label=\"Name\"",
        "text \"Level\" display=\"none\"\ninput value=q aria-label=\"Name\"",
        "text \"Level\" aria-hidden=true\ninput aria-label=\"A\"\ninput aria-label=\"B\"",
        "text \"Level\" aria-hidden=true\nbutton \"Go\" press=go\ninput aria-label=\"B\"",
        "select value=q aria-label=\"Size\"\n  option \"One\" value=\"x\"",
    ] {
        let label = format!("label\n  {}", body.replace('\n', "\n  "));
        assert!(contract::compile(&app(&label)).is_err(), "{label}");
    }
}

#[test]
fn press_names_the_non_widget_arm_even_beside_an_unknown_role() {
    for role in [
        r#"(on ? "option" : "group")"#,
        r#"(on ? "group" : q)"#,
        r#"(match q { case "leaf" => "option", case _ => "group" })"#,
    ] {
        let error =
            contract::compile(&app(&format!("text \"Item\" role={role} press=go"))).unwrap_err();
        assert_eq!(error.id, "lower-press-not-control");
        assert!(error.message.contains("group"), "{error}");
    }
}

/// The bare form of each refusal is warned of nowhere: the refusal replaced the warning.
#[test]
fn no_warning_says_what_the_refusal_says() {
    let (result, warnings) = contract::compile_warned(&app("button press=go width=20 height=20"));
    assert_eq!(result.unwrap_err().id, "lower-control-unnamed");
    assert!(
        warnings.iter().all(|w| w.id != "lower-button-unlabelled"),
        "{warnings:?}"
    );
}

#[test]
fn each_catalogue_fixture_is_what_the_compiler_emits() {
    for id in [
        "lower-control-unnamed",
        "lower-control-image-unnamed",
        "lower-press-not-control",
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../diag/fixtures")
            .join(id);
        let source = std::fs::read_to_string(root.join("input/app.contract")).unwrap();
        let record: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("record.json")).unwrap())
                .unwrap();
        let error = contract::compile(&source).unwrap_err();
        assert_eq!(error.id, record["id"], "{id}");
        assert_eq!(error.message, record["message"], "{id}");
        assert_eq!(error.span.line, record["range"]["line"], "{id}");
        assert_eq!(error.span.col, record["range"]["column"], "{id}");
    }
}

#[test]
fn a_blank_derive_of_the_page_names_nothing() {
    let page = |caption: &str, control: &str| {
        format!("component App:\n  state q = \"x\"\n  derive title = caption\n  derive caption = {caption}\n  action go:\n    q = \"y\"\n  view:\n    column:\n      {control}\n        view width=10 height=10\ncomponent Face(label: string, go: action):\n  view:\n    button aria-label=label press=go:\n      view width=10 height=10\n")
    };
    let button = "button aria-label=title press=go:";
    for (caption, control, named) in [
        ("\" \"", button, false),
        ("\"\"", button, false),
        ("\"Save\"", button, true),
        ("q", button, true),
        ("\" \"", "Face(label=title, go=go)\n      column:", false),
        ("\"Save\"", "Face(label=title, go=go)\n      column:", true),
        // The name of a row hides that of the derive.
        (
            "\" \"",
            "for title in [\"Save\"] key=title:\n       button aria-label=title press=go:",
            true,
        ),
    ] {
        let refused = contract::compile(&page(caption, control)).err();
        let expected = (!named).then_some("lower-control-unnamed");
        assert_eq!(
            refused.as_ref().map(|e| e.id.as_str()),
            expected,
            "{caption} {control}: {refused:?}"
        );
    }
}

/// The names of the fields of `rows`, calls of a component with this body, at each number of
/// calls, and the lines with an ambiguous ID. From two calls on, lowering can share the body.
fn field_names(
    args: &str,
    props: &str,
    body: &str,
    calls: usize,
) -> (Vec<Option<String>>, Vec<u32>) {
    use crate::compiled_components::{boot, find_by_test_id};
    let mut source = String::from("component App:\n  view:\n    column:\n");
    for i in 0..calls {
        let args = args.replace('#', &i.to_string());
        source += &format!("      Row(label=\"L{i}\", field=\"f{i}\"{args})\n");
    }
    source += &format!("component Row(label: string, field: string{props}):\n  view:\n    row:\n");
    source.extend(body.lines().map(|line| format!("      {line}\n")));
    let (plan, warnings) = contract::compile_warned(&source);
    let runner = boot(plan.unwrap()).unwrap();
    let name = |i| {
        let field = find_by_test_id(&runner, &format!("f{i}")).unwrap();
        let props = &runner.kernel().node(field).unwrap().props;
        let name = props.str(exact_kernel_style::PropId::AccessibilityLabel);
        name.map(str::to_owned)
    };
    let repeated = warnings.iter().filter(|w| w.id == "lower-repeated-id");
    // Lines of the body, which the calls stand before.
    let lines = repeated.map(|w| w.span.line - calls as u32 - 6).collect();
    ((0..calls).map(name).collect(), lines)
}

#[test]
fn a_field_has_the_same_name_in_a_shared_row_and_an_expanded_one() {
    let props = ", title: string, by: string";
    let row = "text label id=title\ninput aria-labelledby=by testId=field";
    let fixed = "text label id=\"t\"\ninput aria-labelledby=\"t\" testId=field";
    let own = "text label id=`t-${label}`\ninput aria-labelledby=`t-${label}` testId=field";
    for calls in [1, 2, 8] {
        let all = |named: bool| -> Vec<_> {
            (0..calls).map(|i| named.then(|| format!("L{i}"))).collect()
        };
        let equal = field_names(", title=\"t#\", by=\"t#\"", props, row, calls);
        assert_eq!(equal, (all(true), vec![]), "{calls} equal");
        let unequal = field_names(", title=\"t#\", by=\"u#\"", props, row, calls);
        assert_eq!(unequal, (all(false), vec![]), "{calls} unequal");
        assert_eq!(
            field_names("", "", own, calls),
            (all(true), vec![]),
            "{calls} own"
        );
        // An ID of one element names its field, and an ID of several names none.
        let lines = if calls == 1 { vec![] } else { vec![1] };
        let one = calls == 1;
        assert_eq!(
            field_names("", "", fixed, calls),
            (all(one), lines),
            "{calls} fixed"
        );
    }
}

#[test]
fn each_element_that_shares_a_referenced_id_is_warned_of() {
    let lines = |body: &str| -> Vec<u32> {
        let (plan, warnings) = contract::compile_warned(&app(body));
        plan.unwrap();
        let repeated = warnings.iter().filter(|w| w.id == "lower-repeated-id");
        // `app` puts seven lines before the body.
        repeated.map(|w| w.span.line - 7).collect()
    };
    let field = "input value=q aria-label=\"Name\" aria-labelledby=\"t\"";
    for (body, expected) in [
        (format!("text \"A\" id=\"t\"\ntext \"B\" id=\"t\"\n{field}"), vec![1, 2]),
        (format!("text \"A\" id=\"t\"\nif on\n  {field}\ntext \"B\" id=\"t\""), vec![1, 4]),
        // Nothing refers to the ID.
        ("text \"A\" id=\"t\"\ntext \"B\" id=\"t\"".into(), vec![]),
        // Only one of the two is on the page.
        (
            format!("if on\n  row\n    text \"A\" id=\"t\"\n    {field}\nelse\n  row\n    text \"B\" id=\"t\"\n    {field}"),
            vec![],
        ),
        (format!("for n in [1, 2] key=n\n  row\n    text \"A\" id=\"t\"\n    {field}"), vec![]),
        (
            "for n in [1, 2] key=n\n  row\n    text \"A\" id=`t-${n}`\n    input value=q aria-labelledby=`t-${n}`".into(),
            vec![],
        ),
    ] {
        assert_eq!(lines(&body), expected, "{body}");
    }
}

/// The name of the field on this page, and the lines with an ambiguous ID.
fn field_name(source: &str) -> (Option<String>, Vec<u32>) {
    use crate::compiled_components::{boot, find_by_test_id};
    let (plan, warnings) = contract::compile_warned(source);
    let runner = boot(plan.unwrap()).unwrap();
    let field = find_by_test_id(&runner, "field").unwrap();
    let props = &runner.kernel().node(field).unwrap().props;
    let name = props.str(exact_kernel_style::PropId::AccessibilityLabel);
    let repeated = warnings.iter().filter(|w| w.id == "lower-repeated-id");
    let lines = repeated.map(|w| w.span.line).collect();
    (name.map(str::to_owned), lines)
}

#[test]
fn an_id_shared_by_an_arm_and_its_enclosing_view_names_nothing() {
    let source = r#"component App:
  state enabled = true
  view:
    column:
      text "Outer" id="a"
      if enabled:
        text "Inner" id="a"
        input aria-labelledby="a" testId="field"
"#;
    let (name, mut lines) = field_name(source);
    lines.sort_unstable();
    assert_eq!(name, None);
    assert_eq!(lines, [5, 7]);
}

/// From eight calls on, the type pass expands only one call of a plain component.
#[test]
fn an_id_that_one_of_many_calls_repeats_names_nothing() {
    let row =
        "component Row(label: string, id: string):\n  view:\n    column:\n      text label id=id\n";
    let part = "component Row(label: string, id: string):\n  view:\n    column:\n      text label id=`x-${id}`\n";
    let default = "component Wrap(id: string = \"t\"):\n  view:\n    column:\n      Row(label=\"Z\", id=id)\n";
    let derive = "component Wrap():\n  derive id = \"t\"\n  view:\n    column:\n      Row(label=\"Z\", id=id)\n";
    for (id, call, row, wrap, repeats) in [
        ("\"t\"", "Row(label=\"Z\", id=\"t\")", row, "", true),
        ("\"t\"", "Wrap(id=\"t\")", row, default, true),
        ("\"t\"", "Wrap()", row, default, true),
        ("\"t\"", "Wrap()", row, derive, true),
        ("known", "Row(label=\"Z\", id=known)", row, "", true),
        ("`x-${known}`", "Row(label=\"Z\", id=known)", part, "", true),
        // Only the running app has the value, so the field keeps the title that is known.
        ("\"t\"", "Row(label=\"Z\", id=known)", row, "", false),
    ] {
        for calls in [2, 8, 60] {
            for same in [0, calls - 1] {
                let mut source = format!("component App:\n  state known = \"t\"\n  view:\n    column:\n      text \"A\" id={id}\n      input aria-labelledby={id} aria-label=\"Own\" testId=\"field\"\n");
                for i in 0..calls {
                    source += &if i == same {
                        format!("      {call}\n")
                    } else {
                        format!("      Row(label=\"L{i}\", id=\"t{i}\")\n")
                    };
                }
                source += &format!("{row}{wrap}");
                let expected = if repeats {
                    (Some("Own".into()), vec![5, 10 + calls])
                } else {
                    (Some("A".into()), vec![])
                };
                assert_eq!(field_name(&source), expected, "{call}, {same} of {calls}");
            }
        }
    }
}

#[test]
fn an_id_that_two_components_hold_names_nothing() {
    for calls in [1, 2, 8] {
        for (field_in, page, body) in [
            (
                "page",
                "input aria-labelledby=\"t\" aria-label=\"Own\" testId=\"field\"",
                "text label",
            ),
            (
                "body",
                "text \"Page\"",
                "input aria-labelledby=\"t\" aria-label=\"Own\" testId=field",
            ),
        ] {
            let mut source = format!("component App:\n  view:\n    column:\n      {page}\n");
            for i in 0..calls {
                let field = if i == 0 {
                    "field".into()
                } else {
                    format!("field{i}")
                };
                source += &format!("      First(label=\"B{i}\", field=\"{field}\")\n      Second(label=\"C{i}\")\n");
            }
            source += &format!("component First(label: string, field: string):\n  view:\n    column testId=`box-${{field}}`:\n      text label id=\"t\"\n      {body}\ncomponent Second(label: string):\n  view:\n    column:\n      text label id=\"t\"\n");
            let lines = vec![8 + 2 * calls, 13 + 2 * calls];
            assert_eq!(
                field_name(&source),
                (Some("Own".into()), lines),
                "{field_in}, {calls} calls"
            );
        }
    }
}
