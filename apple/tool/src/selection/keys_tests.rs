use super::*;
use crate::selection::{accessibility, field_handles};

#[test]
fn only_a_submit_pad_with_a_possible_next_hint_needs_the_title() {
    let numeric = r#"inputmode="numeric""#;
    let next = r#"enterkeyhint="next" submit=advance"#;
    let decimal = r#"inputmode="decimal""#;
    let changing_hint = r#"enterkeyhint=(last ? "done" : "next") submit=advance"#;
    let changing_code = r#"autocomplete=(last ? "off" : "one-time-code")"#;
    let qualified_code = r#"autocomplete="section-pin ONE-TIME-CODE webauthn""#;
    for (field, hints, autocomplete, expected) in [
        (numeric, next, "", true),
        (decimal, changing_hint, "", true),
        (r#"type="number""#, next, "", true),
        (numeric, r#"enterkeyhint="done" submit=advance"#, "", false),
        (numeric, r#"enterkeyhint="next""#, "", false),
        ("", next, "", false),
        (numeric, next, r#"autocomplete="one-time-code""#, false),
        (decimal, next, qualified_code, false),
        (numeric, next, changing_code, true),
    ] {
        let plan = contract::compile(&format!(
            r#"component App:
  state last = false
  action advance:
    last = true
  view:
    column:
      input aria-label="Quantity" {field} {hints} {autocomplete}
      input aria-label="Total" inputmode="decimal" submit=advance
"#
        ))
        .unwrap();
        let selected = next_on_pad(&plan);
        assert_eq!(selected, expected, "{field} {hints} {autocomplete}");
    }
}

#[test]
fn separator_keys_follow_the_authored_handler_without_selecting_fields() {
    let plan = |body| {
        contract::compile(&format!(
            "component App:\n  state last = \"\"\n  action move(k: string):\n    last = k\n  view:\n    column:\n      {body}\n"
        )).unwrap()
    };
    let passive = plan(r#"view role="separator" aria-label="Resize""#);
    assert!(accessibility(&passive));
    assert!(!separator_keys(&passive));
    let active = plan(r#"view role="separator" tabindex=0 keydown=move"#);
    assert!(separator_keys(&active));
    assert!(!window_keys(&active));
    assert!(!field_handles(&active, exact_plan::EventKind::Key));
    assert!(separator_keys(&plan("view role=last keydown=move")));
    assert!(!separator_keys(&plan(
        "view role=\"separator\"\n      input aria-label=\"Edit\" keydown=move"
    )));
    let region = plan(r#"view role="region" keydown=move"#);
    assert!(!separator_keys(&region));
    assert!(window_keys(&region));
}
