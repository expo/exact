use super::*;

#[test]
fn seeded_button_fill_keeps_theme_motion_off_authored_colors() {
    let mut css = String::new();
    push_fill(&mut css, Kind::Pressable, 0x1262bbff);
    assert_eq!(css, "background: #1262bbff; transition: none;");
    css.clear();
    push_fill(&mut css, Kind::Button, 0x1262bbff);
    assert_eq!(css, "background: #1262bbff;");
}

#[test]
fn seeded_secret_and_literal_fields_override_word_completion() {
    let mut meta = exact_core_engine::TerminalNodeMeta {
        preferences: Some(Box::new(exact_core_engine::FieldPreferences {
            autocorrect: Some("on".into()),
            spellcheck: Some(true),
            ..Default::default()
        })),
        ..Default::default()
    };
    assert_eq!(
        field_hints(&meta).1,
        InputHints::SPELLCHECK | InputHints::WORD_COMPLETION
    );
    meta.preferences.as_mut().unwrap().text_replacement = Some(false);
    assert_eq!(field_hints(&meta).1, InputHints::SPELLCHECK);
    meta.preferences.as_mut().unwrap().text_replacement = None;
    meta.secure = true;
    assert_eq!(
        field_hints(&meta),
        (
            InputPurpose::Password,
            InputHints::PRIVATE | InputHints::NO_SPELLCHECK
        )
    );
}
