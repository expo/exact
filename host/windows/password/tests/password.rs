use exact_windows_editor::{Field, Refused};
use exact_windows_password::Password;

const FIELD: Field = Field {
    session: 2,
    generation: 4,
    node: 8,
};

#[test]
fn seeded_held_delete_uses_the_private_text_behind_the_mask() {
    for forward in [false, true] {
        for word in [false, true] {
            let mut password = Password::new(FIELD, 1, "ab🦊👩‍🚀z", 32).unwrap();
            password.select_mask(2..3).unwrap();
            let edit = password.delete_key(forward, word, 2).unwrap().unwrap();
            let expected = match (forward, word) {
                (true, true) => 2..10,
                (true, false) => 2..9,
                (false, true) => 0..4,
                (false, false) => 1..4,
            };
            assert_eq!(edit.replaced, expected);
            assert!(edit.inserted.is_empty());
            assert_eq!(password.mask().text, if word { "••" } else { "•••" });
        }
    }
}

#[test]
fn seeded_password_mask_never_uses_input_as_display_text() {
    for n in [8, 64] {
        let input = "a\u{301}👩‍🚀東".repeat(n);
        let mut password = Password::new(FIELD, 9, &input, 1024).unwrap();
        assert_eq!(password.select_command([2, 7]).unwrap(), 1..2);
        let mask = password.mask();
        let expected = "•".repeat(3 * n);
        assert_ne!(input, expected);
        assert_eq!(mask.text, expected);
        assert_eq!(mask.selection, 1..2);
        assert_eq!(password.select(2..3), Err(Refused::Position));
        assert_eq!(password.select(1..2), Err(Refused::Position));
        assert_eq!(password.mask().selection, 1..2);
        password.select_mask(0..0).unwrap();
        password.select_mask(1..2).unwrap();
        assert_eq!(password.select_mask(1..3 * n + 1), Err(Refused::Position));
        assert_eq!(password.delete(false).unwrap().unwrap().replaced, 2..7);
    }
}

#[test]
fn seeded_delete_removes_one_grapheme_and_preserves_the_mount() {
    let mut password = Password::new(FIELD, 9, "東", 6).unwrap();
    let edit = password.insert("👩‍🚀").unwrap().unwrap();
    assert_eq!((edit.field, edit.displayed, edit.revision), (FIELD, 9, 1));
    assert_eq!(edit.replaced, 1..1);
    assert!(!edit.composing);
    assert!(matches!(password.insert("X"), Err(Refused::TooLong)));
    assert_eq!(password.mask().text, "••");
    let edit = password.delete(false).unwrap().unwrap();
    assert_eq!(edit.replaced, 1..6);
    assert_eq!(edit.revision, 2);
    assert_eq!(password.mask().text, "•");
    assert_eq!(password.mask().selection, 1..1);
    assert!(password.delete(true).unwrap().is_none());
}

#[test]
fn seeded_joined_bullet_keeps_typing_and_deletion_on_its_visible_edge() {
    // Join two emoji by inserting a joiner or removing a separator.
    for (text, range, replacement) in [("👩🚀x", 1..1, "\u{200d}"), ("👩‍-🚀x", 1..2, "")]
    {
        let mut password = Password::new(FIELD, 9, text, 10).unwrap();
        password.select_mask(range).unwrap();
        let join = if replacement.is_empty() {
            password.delete(false)
        } else {
            password.insert(replacement)
        };
        assert_eq!(join.unwrap().unwrap().revision, 1);
        let mask = password.mask();
        assert_eq!((mask.text.as_str(), mask.selection), ("••", 1..1));
        let typed = password.insert("!").unwrap().unwrap();
        assert_eq!(typed.replaced, 5..5);
        assert_eq!(password.delete(false).unwrap().unwrap().replaced, 5..6);
        assert_eq!(password.delete(true).unwrap().unwrap().replaced, 5..6);
        assert_eq!(password.delete(false).unwrap().unwrap().replaced, 0..5);
        assert!(password.mask().text.is_empty());
    }
}

#[test]
fn an_action_selects_whole_bullets_even_inside_a_grapheme() {
    for text in ["a\u{301}", "👍🏽"] {
        let mut password = Password::new(FIELD, 1, text, 8).unwrap();
        assert_eq!(password.select_command([0, 1]), Ok(0..1));
        assert_eq!(
            password.insert("X").unwrap().unwrap().replaced,
            0..text.encode_utf16().count()
        );
    }
}

#[test]
fn an_action_replaces_a_range_of_the_secret() {
    use exact_windows_editor::AfterReplacement::*;
    let mut password = Password::new(FIELD, 1, "a👍🏽b", 8).unwrap();
    let edit = password.replace_range(None, "c", End).unwrap().unwrap();
    assert_eq!((edit.replaced, &*edit.inserted), (6..6, "c"));
    let edit = password.replace_range(Some([1, 5]), "xy", Select).unwrap();
    assert_eq!(edit.unwrap().replaced, 1..5);
    assert_eq!(password.mask().selection, 1..3);
    let mut password = Password::new(FIELD, 1, "👍🏽", 8).unwrap();
    for (range, text, reason) in [
        ([1, 2], "x", Refused::Position),
        ([0, 0], "12345", Refused::TooLong),
    ] {
        assert_eq!(
            password.replace_range(Some(range), text, End).err(),
            Some(reason)
        );
        assert_eq!(password.mask().selection, 1..1);
    }
    assert_eq!(password.mask().text, "•");
    assert!(password
        .replace_range(Some([0, 4]), "👍🏽", Select)
        .unwrap()
        .is_none());
    assert_eq!(password.mask().selection, 0..1);
}

#[test]
fn a_toolbar_edit_uses_the_selection_before_blur() {
    use exact_windows_editor::AfterReplacement::Preserve;
    let open = || Password::new(FIELD, 1, "a👍🏽b", 8).unwrap();
    let mut password = open();
    password.select_mask(1..2).unwrap();
    let selection = password.mask().selection;
    let mut reopened = open();
    reopened.select_mask(selection.clone()).unwrap();
    let edit = reopened
        .replace_range(None, "…", Preserve)
        .unwrap()
        .unwrap();
    assert_eq!(edit.replaced, 1..5);
    assert_eq!(reopened.mask().selection, selection);
}
