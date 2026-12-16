use exact_windows_editor::Document;
use exact_windows_form::{Form, FormPlan, Keyboard};

const LETTER: &str = include_str!("../letter.contract");

fn load(src: &str) -> Result<Form, String> {
    let bytes = contract::compile(src).unwrap().encode();
    FormPlan::decode(&bytes)?.open((640, 480))
}

#[test]
fn seeded_placeholder_is_separate_from_the_field_value() {
    let src = LETTER
        .replace("Weekend plans", "")
        .replace("A walk by the river?", "");
    let page = load(&src).unwrap().stage().unwrap();
    assert!(page.fields.iter().all(|field| field.initial.is_empty()));
    assert_eq!(
        page.fields[0].placeholder,
        Some(("Add a subject".into(), 0x246d63ff))
    );
    assert_eq!(
        page.fields[1].placeholder,
        Some(("Write a message".into(), 0x58697aff))
    );
    assert_eq!(page.fields[1].label, "Message");
    assert!(page.labels.iter().any(|item| item.text == "Empty message"));
    let dynamic = src.replace(r#"placeholder="Write a message""#, "placeholder=subject");
    assert!(load(&dynamic).is_err_and(|err| err.contains("placeholder")));
}

#[test]
fn seeded_keyboard_hints_do_not_filter_or_retarget_input() {
    let mut form = load(include_str!("../contact.contract")).unwrap();
    let page = form.stage().unwrap();
    let [email, phone, guests, amount] = &page.fields[..] else {
        panic!("expected four inputs");
    };
    let modes =
        |fields: &[exact_windows_form::Face]| fields.iter().map(|f| f.keyboard).collect::<Vec<_>>();
    let expected = [
        Keyboard::Email,
        Keyboard::Tel,
        Keyboard::Digits,
        Keyboard::Decimal,
    ]
    .map(Some);
    assert_eq!(modes(&page.fields), expected);
    assert_eq!(email.label, "Email address");
    assert_eq!(phone.label, "Phone number");
    assert_eq!(guests.label, "Guests");
    assert_eq!(amount.label, "Budget per guest");
    let mut doc = Document::new(guests.field, page.revision, "").unwrap();
    form.present(page.painted).unwrap();
    form.edit(doc.replace(0..0, "Two 🦊").unwrap().unwrap())
        .unwrap();
    let next = form.stage().unwrap();
    assert_eq!(modes(&next.fields), expected);
    assert!(next.labels.iter().any(|l| l.text == "Two 🦊"));
}

#[test]
fn keyboard_hints_apply_only_to_the_named_field() {
    for (mode, hint) in [
        ("text", Keyboard::Text),
        ("uRL", Keyboard::Url),
        ("search", Keyboard::Search),
        ("number", Keyboard::Digits),
    ] {
        let src = LETTER.replace(
            "textarea value",
            &format!(r#"textarea inputmode="{mode}" value"#),
        );
        let page = load(&src).unwrap().stage().unwrap();
        assert_eq!(page.fields[0].keyboard, None);
        assert_eq!(page.fields[1].keyboard, Some(hint));
    }
}

#[test]
fn seeded_compiled_form_mounts_its_own_fields_and_initial_text() {
    let mut form = load(LETTER).unwrap();
    let page = form.stage().unwrap();
    let [title, body] = &page.fields[..] else {
        panic!("the supplied plan has two fields");
    };
    assert_eq!(title.label, "Subject");
    assert!(!title.multiline);
    assert_eq!(title.max_length, Some(80));
    assert_eq!(body.label, "Message");
    assert!(body.multiline);
    assert_eq!(&*title.initial, "Weekend plans");
    assert_eq!(&*body.initial, "A walk by the river?");
    let mut draft = Document::new(title.field, page.revision, &title.initial).unwrap();
    form.present(page.painted).unwrap();
    form.edit(draft.replace(8..13, "walk 🦊").unwrap().unwrap())
        .unwrap();
    let next = form.stage().unwrap();
    assert!(next.labels.iter().any(|l| l.text == "Weekend walk 🦊"));
}

#[test]
fn seeded_label_roles_are_distinct_from_transparent_text() {
    let page = load(LETTER).unwrap().stage().unwrap();
    assert!(page.labels.iter().all(|label| label.color & 255 != 0));
    let clear = LETTER.replace("-exact-label", "#00000000");
    let page = load(&clear).unwrap().stage().unwrap();
    assert!(page
        .labels
        .iter()
        .any(|label| label.text == "Subject" && label.color == 0));

    let plan = contract::compile(include_str!("../contact.contract")).unwrap();
    let small = FormPlan::decode(&plan.encode())
        .unwrap()
        .open((420, 446))
        .unwrap();
    let page = small.stage().unwrap();
    assert!(page.labels.iter().all(|l| l.area.y + l.area.h <= 446));
}

#[test]
fn mount_count_and_dimensions_follow_the_plan() {
    let note = include_str!("../../tests/edit.contract");
    let first = load(note).unwrap().stage().unwrap();
    assert_eq!(first.fields.len(), 1);
    assert_eq!(first.fields[0].label, "Note");
    assert!(first.fields[0].initial.is_empty());

    let oversized = note.replace("height=38", "height=900");
    let form = load(&oversized).unwrap();
    assert!(form.stage().is_err_and(|e| e.contains("inside the window")));
}

#[test]
fn seeded_plans_that_can_diverge_from_a_live_control_are_refused() {
    for (from, to, reason) in [
        (
            "input value=",
            r#"input inputmode="none" value="#,
            "inputmode",
        ),
        (
            "input value=",
            r#"input inputmode="bogus" value="#,
            "inputmode",
        ),
        (
            "input value=",
            r#"input inputmode=(body == "" ? "email" : "tel") value="#,
            "constant inputmode",
        ),
        ("body = value", "body = \"locked\"", "own state"),
        ("input=edit", "input=rename", "own state"),
        (
            "value=body input=edit",
            "value=subject input=rename",
            "distinct",
        ),
        (
            "maxlength=80",
            "maxlength=(body == \"\" ? 40 : 80)",
            "Maxlength",
        ),
        ("height=42", "height=(body == \"\" ? 38 : 42)", "layout"),
        (
            "input value=",
            "input type=\"password\" value=",
            "plain text",
        ),
        ("input value=", "input readonly=true value=", "Editable"),
        ("input value=", "input disabled=true value=", "Disabled"),
        (
            "textarea value",
            "if subject != \"\":\n        textarea value",
            "region",
        ),
        (
            "text subject",
            "button press=rename(\"again\"):\n        text subject",
            "only views",
        ),
    ] {
        let bytes = contract::compile(&LETTER.replace(from, to))
            .unwrap()
            .encode();
        match FormPlan::decode(&bytes) {
            Err(message) => assert!(
                message.to_lowercase().contains(&reason.to_lowercase()),
                "{to}: {message}"
            ),
            Ok(_) => panic!("accepted {to}"),
        }
    }
    assert!(FormPlan::decode(b"not a plan").is_err());
    let empty = "component App:\n  view:\n    text \"Hello\"\n";
    assert!(load(empty).is_err_and(|e| e.contains("textarea")));
}

#[test]
fn seeded_submit_cannot_overwrite_an_editor_even_on_a_later_field() {
    let source = include_str!("../contact.contract");
    load(source).expect("a review can read the draft");
    for write in ["guests = \"\"", "amount = guests", "email = guests"] {
        let bad = source.replace(
            "reviewed = guests",
            &format!("reviewed = guests\n    {write}"),
        );
        assert!(
            load(&bad).is_err_and(|err| err.contains("submit")),
            "{write}"
        );
    }
}

#[test]
fn seeded_enter_reads_the_draft_between_edits_while_paint_waits() {
    let mut form = load(include_str!("../contact.contract")).unwrap();
    let page = form.stage().unwrap();
    let shown = page.revision;
    assert_eq!(
        page.fields.iter().map(|f| f.submit).collect::<Vec<_>>(),
        [false, false, true, false]
    );
    let field = page.fields[2].field;
    let mut doc = Document::new(field, shown, "").unwrap();
    assert!(form.submit(field, shown, 0).is_err());
    form.present(page.painted).unwrap();
    assert!(form.submit(page.fields[1].field, shown, 0).is_err());
    assert!(form.submit(field, shown + 1, 0).is_err());
    let mut foreign = field;
    foreign.generation += 1;
    assert!(form.submit(foreign, shown, 0).is_err());
    form.edit(doc.replace(0..0, "4").unwrap().unwrap()).unwrap();
    let pending = form.stage().unwrap();
    assert!(form.submit(field, shown, 0).is_err());
    form.submit(field, shown, 1).unwrap();
    form.edit(doc.replace(0..1, "5").unwrap().unwrap()).unwrap();
    assert!(form.submit(field, shown, 1).is_err());
    assert!(form.present(pending.painted).unwrap());
    let page = form.stage().unwrap();
    let label = |text| page.labels.iter().any(|l| l.text == text);
    assert!(label("Reviewing party of 4"));
    assert!(label("5"));
    form.present(page.painted).unwrap();
    form.submit(field, page.revision, 2).unwrap();
    assert!(form
        .stage()
        .unwrap()
        .labels
        .iter()
        .any(|l| l.text == "Reviewing party of 5"));
}
