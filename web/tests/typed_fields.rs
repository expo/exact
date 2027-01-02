//! Publications for typed-fields-browser.test.mjs: fields whose app ignores an unfinished value
//! or corrects a finished one.
use exact_static_web::{build, Build};
use std::{fs, path::Path};

const FIELDS: &str = include_str!("fixtures/typed-fields.contract");
const KEPT: &str = include_str!("fixtures/kept-fields.contract");
const SUBMIT: &str = r#"component App:
  state sent = 0
  state day = "2026-12-24"
  action send:
    sent = sent + 1
  view:
    column:
      input type="date" value=day submit=send aria-label="Day"
      input type="time" submit=send aria-label="Time"
      input type="datetime-local" submit=send aria-label="Local"
      text `${sent}` role="status"
"#;

const NUMBER: &str = r#"component App:
  state count = 7
  action setCount(value: string):
    count = parseNumber(value) ?? 7
  view:
    column:
      input type="number" value=count.toString() input=setCount aria-label="Count"
      text `${count}` role="status"
"#;

fn publish(name: &str, source: &str, development: bool) -> String {
    let temp = tempfile::tempdir().unwrap();
    let app = include_str!("../../apps/hello/app.json");
    fs::write(temp.path().join("app.json"), app).unwrap();
    fs::write(temp.path().join("app.contract"), source).unwrap();
    let out = temp.path().join("site");
    let result = build(&Build {
        app: temp.path().into(),
        out: out.clone(),
        development,
        fragment: None,
    });
    assert_eq!(result.exit_code, 0, "{name}: {:?}", result.findings);
    let html = fs::read_to_string(out.join("index.html")).unwrap();
    if let Some(dest) = std::env::var_os("EXACT_TYPED_FIELDS") {
        fs::write(Path::new(&dest).join(format!("{name}.html")), &html).unwrap();
    }
    html
}

#[test]
fn only_a_page_with_a_typed_field_carries_its_guard() {
    let routed = routed(FIELDS);
    for (name, source) in [("fields", FIELDS), ("routed", &routed), ("number", NUMBER)] {
        for (mode, development) in [("release", false), ("development", true)] {
            let html = publish(&format!("{name}-{mode}"), source, development);
            assert!(html.contains("controlTyping("), "{name}-{mode}");
        }
    }
    let text = NUMBER.replace("type=\"number\"", "type=\"text\"");
    assert!(!publish("text", &text, false).contains("controlTyping("));
    let unbound = SUBMIT.replace(" value=day", "");
    for (name, source) in [("submit", SUBMIT), ("unbound", &unbound)] {
        let html = publish(name, source, false);
        assert!(html.contains("controlKeys("), "{name}");
        assert!(!html.contains("controlTyping("), "{name}");
    }
    let no_submit = FIELDS.replace(" submit=send", "");
    assert!(!publish("no-submit", &no_submit, false).contains("_submitRun"));
}

fn routed(source: &str) -> String {
    let form = source.replace("component App:", "component Form:");
    format!(
        "routes nav:\n  form \"/\" render=build Form\n\ncomponent App:\n  view:\n    main:\n      outlet\n\n{form}"
    )
}

#[test]
fn only_an_address_that_can_be_given_spaces_carries_their_helper() {
    for (name, source) in [("kept", KEPT), ("kept-routed", &routed(KEPT))] {
        for (mode, development) in [("release", false), ("development", true)] {
            let html = publish(&format!("{name}-{mode}"), source, development);
            assert!(html.contains("controlText("), "{name}-{mode}");
            // The markup holds what the browser keeps of the first value.
            assert!(html.contains("value=\"PAD\""), "{name}-{mode}");
            assert!(!html.contains("value=\" PAD \""), "{name}-{mode}");
        }
    }
    let form = |kind: &str, first: &str, body: &str, view: &str| {
        let source = format!(
            "component App:\n  state link = \"{first}\"\n  state shown = true\n  action edit(text: string):\n{body}\n  action clear:\n    link = \"\"\n    shown = !shown\n  view:\n    column:\n{view}\n      button \"Clear\" press=clear\n      text link\n"
        );
        publish("address", &source.replace("KIND", kind), false).contains("controlText(")
    };
    let field = "      input type=\"KIND\" value=link input=edit aria-label=\"Link\"";
    let hidden = format!("      if shown:\n  {field}");
    let beside = format!("{field}\n      input value=link input=edit aria-label=\"Name\"");
    let store = "    link = text";
    for (kind, first, body, view, expected) in [
        ("url", "", store, field, false),
        ("email", "", store, field, false),
        ("text", "", "    link = text + \" \"", field, false),
        (
            "email",
            "",
            "    if text != \"q\":\n      link = text",
            field,
            false,
        ),
        ("email", "", store, &hidden, false),
        // A field that returns is given the spaces that a person typed into it.
        ("url", "", store, &hidden, true),
        ("email", "", store, &beside, true),
        ("email", "", "    link = text + \" \"", field, true),
        ("email", "", "    link = shown ? \" a\" : text", field, true),
        ("url", " a", store, field, true),
    ] {
        assert_eq!(
            form(kind, first, body, view),
            expected,
            "{kind} {first:?} {body} {view}"
        );
    }
}

#[test]
fn a_plain_input_omits_the_caret_helper() {
    for (name, edit, expected) in [
        ("plain", "value", false),
        ("upper", "value.toUpperCase()", true),
        ("slice", "value.slice(0, 5)", true),
    ] {
        let source = FIELDS.replace("value.toUpperCase()", edit);
        let html = publish(name, &source, false);
        assert_eq!(html.contains("caretInside("), expected, "{name}");
    }
}

const SHARED: &str = r#"component App:
  state email = ""
  state phone = ""
  state url = ""
  state name = ""
  state count = 7
  action setPhone(value: string):
    phone = value
  action setUrl(value: string):
    url = value
  action setName(value: string):
    name = value
  action edit(value: string):
    email = value
  action setCount(value: string):
    count = parseNumber(value) ?? 7
  view:
    column:
      Field(kind="email", value=email, input=edit, label="Email")
      Field(kind="tel", value=phone, input=setPhone, label="Phone")
      Field(kind="url", value=url, input=setUrl, label="Site")
      Field(kind="number", value=count.toString(), input=setCount, label="Count")
      Field(kind="text", value=name, input=setName, label="Name")
      text `${email} ${phone} ${url} ${name} ${count}` role="status"

component Field(kind: string, value: string, input: action(string), label: string):
  view:
    column:
      input
        type=(kind == "email" ? "email" : kind == "tel" ? "tel" : kind == "url" ? "url" : kind == "number" ? "number" : "text")
        value=value
        input=input
        aria-label=label
"#;

#[test]
fn each_call_can_fix_its_own_input_type() {
    let text = SHARED.replace("kind=\"number\"", "kind=\"text\"");
    for (mode, development) in [("release", false), ("development", true)] {
        let html = publish(&format!("shared-{mode}"), SHARED, development);
        assert!(html.contains("controlTyping("));
        let html = publish(&format!("plain-{mode}"), &text, development);
        assert!(!html.contains("controlTyping("));
    }

    let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/hello/app.contract");
    let changing = SHARED.replace("kind=\"email\"", "kind=email");
    let findings = exact_static_web::check_source(&entry, &changing);
    assert!(
        findings
            .iter()
            .any(|d| d.id == "web.input-invalid" && d.message.contains("text or password")),
        "{findings:?}"
    );
}
