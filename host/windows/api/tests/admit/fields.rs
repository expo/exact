use super::*;

#[test]
fn field_range_in_an_action() {
    for tag in ["textarea", "input"] {
        let source = format!(
            r#"component App:
  state draft = "😀猫B"
  action choose:
    focus("draft")
    setSelectionRange("draft", 2, 3)
  view:
    column:
      {tag} id="draft" bind=draft aria-label="Draft"
      button "Select word" press=choose
"#
        );
        assert_eq!(
            admit(&plan(&source), &App::default()).unwrap(),
            Runner::Standard
        );
        let answer = source.replace("2, 3)", "2, 3, then=selected)\n  action selected(outcome: string, start: number, end: number):\n    draft = outcome");
        let refusal = refused(&plan(&answer));
        assert!(
            refusal.contains("setSelectionRange") && refusal.contains("then="),
            "{refusal}"
        );
    }
}

#[test]
fn a_range_replacement_in_an_action() {
    for (tag, arguments) in [
        ("textarea", ""),
        ("input", ", 1, 2"),
        ("input type=\"password\"", ", 1, 2, \"end\""),
    ] {
        let source = format!(
            r#"component App:
  state draft = "a🦊b"
  action insert:
    setRangeText("draft", "🙂"{arguments})
  view:
    column:
      {tag} id="draft" bind=draft aria-label="Draft"
      button "Insert" press=insert
"#
        );
        let runner = admit(&plan(&source), &App::default());
        assert_eq!(runner.unwrap(), Runner::Standard, "{source}");
    }
}

#[test]
fn a_password_cannot_start_a_composition() {
    let field = plan(
        r#"component App:
  state count = 0
  action begin(value: string):
    count = count + 1
  view:
    input type="password" compositionstart=begin aria-label="Secret"
"#,
    );
    let message = refused(&field);
    assert!(
        message.contains("compositionstart") && message.contains("password"),
        "{message}"
    );
}

#[test]
fn a_range_needs_a_field() {
    for (name, arguments) in [("setSelectionRange", "2, 3"), ("setRangeText", "\"x\"")] {
        let page = plan(&format!(
            r#"component App:
  action choose:
    {name}("draft", {arguments})
  view:
    button "Change" press=choose
"#
        ));
        let message = refused(&page);
        assert!(
            message.contains(name) && message.contains("input"),
            "{message}"
        );
    }
}

#[test]
fn the_file_button_takes_filters_several_files_and_folders() {
    let input = |folder: bool| {
        view(&format!(
            r#"input type="file" accept=".csv" multiple webkitdirectory={folder} aria-label="Import""#
        ))
    };
    for folder in [false, true] {
        assert_eq!(
            admit(&input(folder), &App::default()).unwrap(),
            Runner::Standard
        );
    }
}

#[test]
fn a_colour_input_is_a_button_of_the_standard_program() {
    let app = App::default();
    let page = |attributes: &str| {
        plan(&format!(
            "component App:\n  state old = \"\"\n  action down:\n    preventDefault()\n  action start(value: string):\n    old = value\n  view:\n    column scale=0.5:\n      input type=\"color\" value=\"#123456\" {attributes} aria-label=\"Accent\"\n"
        ))
    };
    assert_eq!(
        admit(&page("pointerdown=down"), &app).unwrap(),
        Runner::Standard
    );
    let message = refused(&page("alpha=true"));
    assert!(message.contains("Alpha"), "{message}");
    let message = refused(&page("autofocus=true"));
    assert!(message.contains("`autofocus`"), "{message}");
    for event in ["submit=down", "compositionstart=start"] {
        let message = refused(&page(event));
        assert!(message.contains("Handle `change`"), "{message}");
    }
}

#[test]
fn a_type_that_changes_cannot_become_a_colour() {
    let page = |other: &str| {
        plan(&format!(
            "component App:\n  state on = false\n  view:\n    input type=(on ? \"{other}\" : \"text\") aria-label=\"Value\"\n"
        ))
    };
    let runner = admit(&page("password"), &App::default());
    assert_eq!(runner.unwrap(), Runner::Standard);
    let message = refused(&page("color"));
    assert!(message.contains("`color`"), "{message}");
}

#[test]
fn decorations_belong_to_plain_fields() {
    let source = r##"decoration comment color="#15803d" font-style="italic"
component Example:
  state draft = "let x = 1;\n// note"
  derive start = draft.indexOf("//")
  derive marks = TextDecorations(value=draft, spans=start < 0 ? [] : [TextDecorationSpan(name="comment", start=start, end=draft.length)])
  action edit(value: string)
    draft = value
  view:
    textarea value=draft input=edit decorations=marks font-family="monospace" aria-label="Source"
"##;
    assert_eq!(
        admit(&plan(source), &App::default()).unwrap(),
        Runner::Standard
    );
    let color = source.replace(" font-style=\"italic\"", "");
    for tag in [
        "input",
        "input type=\"search\"",
        "input type=\"tel\"",
        "input type=\"email\"",
        "input type=\"url\"",
    ] {
        admit(&plan(&color.replace("textarea", tag)), &App::default()).unwrap();
    }
    let label = color.replace("textarea value=draft input=edit", "text draft");
    assert!(refused(&plan(&label)).contains("only on fields"));
}
