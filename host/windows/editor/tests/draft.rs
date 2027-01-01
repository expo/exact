//! Typing and app writes meet in one field (LLP 1271.002 D3).
use exact_windows_editor::draft::{Draft, Ledger, Published, Sent};
use exact_windows_editor::{Document, Edit, Field};

const FIELD: Field = Field {
    session: 1,
    generation: 1,
    node: 4,
};

/// An editor whose answers arrive when the test says so.
struct Editor(Draft);

impl Editor {
    fn open(ledger: &Ledger) -> Self {
        Self(Draft::new(FIELD, &ledger.publish()))
    }

    fn append(&mut self, inserted: &str) -> Sent {
        let end = self.0.text().encode_utf16().count();
        self.0.edit(end..end, inserted)
    }

    fn paste(&mut self, replaced: std::ops::Range<usize>, inserted: &str) -> Sent {
        self.0.paste(Edit {
            field: FIELD,
            displayed: 0,
            revision: 0,
            replaced,
            inserted: inserted.into(),
            composing: false,
        })
    }

    fn change(&mut self, replaced: std::ops::Range<usize>, inserted: &str, marked: bool) -> Sent {
        self.0.record(Edit {
            field: FIELD,
            displayed: 0,
            revision: 0,
            replaced,
            inserted: inserted.into(),
            composing: marked,
        })
    }

    fn receive(&mut self, published: &Published) -> Option<Sent> {
        self.0.receive(published, 100)?.sent
    }
}

#[test]
fn seeded_a_late_answer_never_rewinds_typing() {
    let mut ledger = Ledger::new(Some(""));
    let mut editor = Editor::open(&ledger);
    let mut answers = Vec::new();
    for ch in ["a", "b", "c"] {
        let sent = editor.append(ch);
        assert!(ledger.take(&sent));
        assert!(!ledger.take(&sent), "one edit counts once");
        ledger.observe(Some(&sent.text));
        answers.push(ledger.publish());
    }
    for answer in &answers {
        assert!(editor.receive(answer).is_none());
    }
    assert_eq!((editor.0.text().as_str(), ledger.text()), ("abc", "abc"));
}

#[test]
fn seeded_typing_after_a_submit_survives_the_clear() {
    let mut ledger = Ledger::new(Some(""));
    let mut editor = Editor::open(&ledger);
    let hello = editor.append("hello");
    // The person types on before the app's clear reaches the editor.
    let next = editor.append("w");
    assert!(ledger.take(&hello));
    ledger.observe(Some("hello"));
    ledger.observe(Some(""));
    assert!(!ledger.take(&next));
    assert_eq!(ledger.text(), "");
    let again = editor.receive(&ledger.publish()).unwrap();
    assert_eq!(editor.0.text(), "w");
    assert!(ledger.take(&again));
    ledger.observe(Some("w"));
    assert!(editor.receive(&ledger.publish()).is_none());
    assert_eq!((editor.0.text().as_str(), ledger.text()), ("w", "w"));
}

#[test]
fn seeded_a_loaded_value_keeps_an_edit_the_app_had_not_seen() {
    let mut ledger = Ledger::new(Some("old"));
    let mut editor = Editor::open(&ledger);
    let sent = editor.append("!");
    ledger.observe(Some("狐🦊 loaded"));
    assert!(!ledger.take(&sent));
    let again = editor.receive(&ledger.publish()).unwrap();
    assert_eq!(editor.0.text(), "狐🦊 loaded!");
    // A second write can arrive before the repeated edit does.
    ledger.observe(Some("newer"));
    assert!(!ledger.take(&again));
    let again = editor.receive(&ledger.publish()).unwrap();
    assert!(ledger.take(&again));
    assert_eq!(
        (editor.0.text().as_str(), ledger.text()),
        ("newer!", "newer!")
    );
}

#[test]
fn seeded_a_repeated_deletion_stays_on_whole_characters() {
    let mut ledger = Ledger::new(Some("abc"));
    let mut editor = Editor::open(&ledger);
    editor.0.edit(1..2, "");
    ledger.observe(Some("🦊🦊"));
    let again = editor.receive(&ledger.publish()).unwrap();
    assert_eq!(editor.0.text(), "🦊");
    assert!(ledger.take(&again));
    // Nothing is left to delete from an empty text.
    editor.0.edit(0..2, "");
    ledger.observe(Some(""));
    assert!(editor.receive(&ledger.publish()).is_some());
    assert_eq!(editor.0.text(), "");
}

#[test]
fn seeded_a_write_replays_only_the_fitting_part_of_a_paste_or_commit() {
    for (parts, limit, marked, expected) in [
        (&["bcdef"][..], 6, false, "1234bc"),
        (&["bcdefg"], 6, false, "1234bc"),
        (&["b😀😀gh"], 6, false, "1234b"),
        (&["bcdefg"], 6, true, "1234bc"),
        (&["b😀😀gh"], 6, true, "1234b"),
        (&["bcdef", "g", "h"], 6, true, "1234bc"),
        (&["😀", "x"], 5, true, "1234"),
        (&["😀", "x"], 5, false, "1234x"),
    ] {
        let mut ledger = Ledger::new(Some("a"));
        let mut editor = Editor::open(&ledger);
        let mut doc = Document::new(FIELD, 0, "a").unwrap().with_limit(limit);
        if marked {
            doc.mark(Some(1..1)).unwrap();
        }
        for part in parts {
            let at = doc.units();
            editor.0.record(doc.replace(at..at, part).unwrap().unwrap());
        }
        if let Some(trim) = doc.mark(None).unwrap() {
            editor.0.record(trim);
        }
        ledger.observe(Some("1234"));
        let answer = editor.0.receive(&ledger.publish(), limit).unwrap();
        assert_eq!(answer.text, expected, "{parts:?}, marked={marked}");
        assert_eq!(answer.caret, expected.encode_utf16().count());
        assert!(ledger.take(&answer.sent.unwrap()));
        assert_eq!(ledger.text(), expected);
    }
}

#[test]
fn seeded_a_replacement_replays_only_if_a_whole_character_fits() {
    for (inserted, expected) in [("xyz", "1234x"), ("🦊", "12345")] {
        let mut ledger = Ledger::new(Some("ab"));
        let mut editor = Editor::open(&ledger);
        editor.0.edit(1..2, inserted);
        ledger.observe(Some("12345"));
        editor.0.receive(&ledger.publish(), 5).unwrap();
        assert_eq!(editor.0.text(), expected);
    }
}

#[test]
fn seeded_an_app_that_ignores_its_input_does_not_undo_it() {
    let mut ledger = Ledger::new(Some("fixed"));
    let mut editor = Editor::open(&ledger);
    let sent = editor.append("?");
    assert!(ledger.take(&sent));
    ledger.observe(Some("fixed"));
    assert!(editor.receive(&ledger.publish()).is_none());
    assert_eq!(
        (editor.0.text().as_str(), ledger.text()),
        ("fixed?", "fixed?")
    );
}

#[test]
fn seeded_a_rewritten_input_reaches_the_editor() {
    let mut ledger = Ledger::new(Some(""));
    let mut editor = Editor::open(&ledger);
    let first = editor.append("a");
    let second = editor.append("b");
    assert!(ledger.take(&first));
    ledger.observe(Some("A"));
    assert!(!ledger.take(&second));
    let again = editor.receive(&ledger.publish()).unwrap();
    assert_eq!(again.text, "Ab");
    assert!(ledger.take(&again));
    ledger.observe(Some("AB"));
    assert!(editor.receive(&ledger.publish()).is_none());
    assert_eq!(editor.0.text(), "AB");
}

#[test]
fn seeded_a_write_of_the_apps_own_answers_no_edit() {
    let mut ledger = Ledger::new(Some(""));
    let mut editor = Editor::open(&ledger);
    let sent = editor.append("a");
    ledger.take(&sent);
    ledger.observe(Some("A"));
    assert!(editor.0.waits());
    editor.receive(&ledger.publish());
    assert_eq!(editor.0.text(), "A");
    ledger.observe(Some("B"));
    assert!(!editor.0.waits());
    editor.receive(&ledger.publish());
    assert_eq!(editor.0.text(), "B");
}

#[test]
fn a_rejected_edit_is_not_made_again() {
    let mut ledger = Ledger::new(Some("ab"));
    let mut editor = Editor::open(&ledger);
    let edits = ["c", "d"].map(|text| editor.append(text));
    // The second edit was made before the editor saw the first answer.
    for sent in &edits {
        ledger.reject(sent);
        assert!(!ledger.take(sent));
    }
    let written = editor.0.receive(&ledger.publish(), 100).unwrap();
    assert_eq!(written.text, "ab");
    assert!(written.sent.is_none() && !editor.0.waits());
    // An edit that comes twice changes nothing.
    let serial = ledger.serial();
    ledger.reject(&edits[1]);
    assert_eq!(ledger.serial(), serial);
    let sent = editor.append("e");
    assert!(ledger.take(&sent));
    assert_eq!(ledger.text(), "abe");
}

#[test]
fn a_change_after_a_dropped_one_leaves_the_apps_text() {
    // The field is locked when the first change arrives and open again for the second.
    for (later, marked, expected) in [("", false, "ab"), ("に", true, "abに")] {
        let mut ledger = Ledger::new(Some("ab"));
        let mut editor = Editor::open(&ledger);
        let first = editor.change(2..2, "n", marked);
        let second = editor.change(2..3, later, marked);
        ledger.reject(&first);
        assert!(!ledger.take(&second));
        let written = editor.0.receive(&ledger.publish(), 100).unwrap();
        assert_eq!(written.text, expected);
    }
}

#[test]
fn a_composition_made_again_outlives_the_drop_of_its_first_update() {
    let mut ledger = Ledger::new(Some("ab"));
    let mut editor = Editor::open(&ledger);
    let first = editor.change(2..2, "n", true);
    let second = editor.change(2..3, "に", true);
    ledger.replace("x");
    assert!(editor.0.receive(&ledger.publish(), 100).unwrap().text == "xに");
    ledger.reject(&first);
    let written = editor.0.receive(&ledger.publish(), 100).unwrap();
    assert_eq!(written.text, "xに");
    // When the second update is dropped too, nothing of the composition stays.
    ledger.reject(&second);
    let written = editor.0.receive(&ledger.publish(), 100).unwrap();
    assert_eq!(written.text, "x");
    assert!(written.sent.is_none());
}

#[test]
fn a_refused_paste_leaves_the_text_and_the_selection() {
    let mut ledger = Ledger::new(Some("a🦊bc"));
    let mut editor = Editor::open(&ledger);
    for _ in 0..3 {
        let sent = editor.paste(1..3, "pasted");
        ledger.refuse(&sent);
        assert!(!ledger.take(&sent));
        let written = editor.0.receive(&ledger.publish(), 100).unwrap();
        assert_eq!(written.text, "a🦊bc");
        assert_eq!(written.restored, Some(1..3));
        assert!(written.sent.is_none() && !editor.0.waits());
        assert_eq!(ledger.publish().refused.len(), 1);
    }
    // The action can write the field itself. Its text wins, with the caret at the end.
    let sent = editor.paste(1..3, "pasted");
    ledger.refuse(&sent);
    ledger.observe(Some("PASTED"));
    let written = editor.0.receive(&ledger.publish(), 100).unwrap();
    assert_eq!((written.text.as_str(), written.caret), ("PASTED", 6));
    assert!(written.restored.is_none());
}

#[test]
fn edits_around_a_refused_paste_are_made_again_without_it() {
    // Each edit replaces a letter that the paste left alone.
    let edits = [("a", "xa"), ("a", ""), ("c", "yc"), ("c", ""), ("d", "dz")];
    let edit = |draft: &mut Draft, (letter, new): (&str, &str)| {
        if let Some(at) = draft.text().find(letter) {
            draft.edit(at..at + 1, new);
        }
    };
    for first in edits {
        for second in edits {
            let mut ledger = Ledger::new(Some("abcd"));
            let mut plain = Editor::open(&ledger);
            let mut editor = Editor::open(&ledger);
            let paste = editor.paste(1..2, "12345");
            for next in [first, second] {
                edit(&mut plain.0, next);
                edit(&mut editor.0, next);
            }
            ledger.refuse(&paste);
            let sent = editor.receive(&ledger.publish()).unwrap();
            assert_eq!(sent.text, plain.0.text(), "{first:?}, {second:?}");
            assert!(ledger.take(&sent));
        }
    }
}

#[test]
fn deleting_into_a_refused_paste_spares_the_text_beside_it() {
    // Backspace twice, then a letter, and a selection over the end of the paste.
    for (edits, expected) in [
        (&[(3..4, ""), (2..3, ""), (2..2, "!")][..], "ab!cd"),
        (&[(3..5, "?")], "ab?d"),
        (&[(1..3, "")], "acd"),
    ] {
        let mut ledger = Ledger::new(Some("abcd"));
        let mut editor = Editor::open(&ledger);
        let paste = editor.paste(2..2, "12");
        for (range, text) in edits {
            editor.0.edit(range.clone(), text);
        }
        ledger.refuse(&paste);
        let sent = editor.receive(&ledger.publish()).unwrap();
        assert_eq!(sent.text, expected, "{edits:?}");
    }
}

#[test]
fn later_edits_leave_what_a_refused_paste_replaced() {
    // "12" goes in place of "cd", so the person sees "ab12ef".
    let edits: &[(&[(std::ops::Range<usize>, &str)], &str)] = &[
        (&[(1..4, "")], "acdef"),
        (&[(1..3, "")], "acdef"),
        (&[(1..3, "?")], "a?cdef"),
        (&[(2..5, "")], "abcdf"),
        (&[(3..5, "?")], "abcd?f"),
        (&[(2..4, "?")], "abcd?ef"),
        (&[(2..3, ""), (1..2, "")], "acdef"),
        (&[(3..4, ""), (2..3, ""), (1..2, "")], "acdef"),
        (&[(2..4, ""), (2..3, "")], "abcdf"),
        // Typed inside the paste, then taken out again or kept.
        (&[(3..3, "?"), (3..4, "")], "abcdef"),
        (&[(3..3, "?"), (2..3, "")], "abcd?ef"),
        (&[(3..3, "?"), (4..5, ""), (4..4, "!")], "abcd?!ef"),
        (&[(1..4, "?"), (0..1, ""), (2..3, "")], "?cde"),
        // An edit from one side to the other takes what stood between.
        (&[(1..5, "?")], "a?f"),
        (&[(1..5, "?"), (0..1, ""), (1..2, "!")], "?!"),
    ];
    for (edits, expected) in edits {
        let mut ledger = Ledger::new(Some("abcdef"));
        let mut editor = Editor::open(&ledger);
        let paste = editor.paste(2..4, "12");
        for (range, text) in *edits {
            editor.0.edit(range.clone(), text);
        }
        ledger.refuse(&paste);
        let sent = editor.receive(&ledger.publish()).unwrap();
        assert_eq!(sent.text, *expected, "{edits:?}");
    }
}

#[test]
fn any_two_edits_after_a_refused_paste_keep_what_they_did_to_the_rest() {
    let without = |text: &str, gone: [char; 2]| text.replace(gone, "");
    for (low, high, second, third) in (0..=6).flat_map(|low| {
        (low..=6).flat_map(move |high| {
            (0..=7).flat_map(move |at| (at..=7).map(move |end| (low, high, at, end)))
        })
    }) {
        let mut ledger = Ledger::new(Some("abcdef"));
        let mut editor = Editor::open(&ledger);
        let paste = editor.paste(2..4, "12");
        editor.0.edit(low..high, "?");
        let units = editor.0.text().len();
        editor.0.edit(second.min(units)..third.min(units), "!");
        let shown = editor.0.text();
        ledger.refuse(&paste);
        let sent = editor.receive(&ledger.publish()).unwrap().text;
        let edits = [low..high, second..third];
        let rest = without(&sent, ['c', 'd']);
        assert_eq!(rest, without(&shown, ['1', '2']), "{edits:?}");
        assert!(sent.contains("cd") || sent.len() == rest.len(), "{edits:?}");
    }
}

#[test]
fn refusals_do_not_pile_up_when_the_action_writes_the_field() {
    let mut ledger = Ledger::new(Some(""));
    let mut editor = Editor::open(&ledger);
    for own in ["42", "4242", "424242"] {
        let sent = editor.paste(0..0, "4 2");
        ledger.observe(Some(own));
        ledger.refuse(&sent);
        editor.receive(&ledger.publish());
        assert_eq!(editor.0.text(), own);
        assert_eq!(ledger.publish().refused, [sent.revision]);
    }
    // The editor has seen neither answer yet, so both stay.
    let first = editor.paste(0..0, "1");
    let second = editor.paste(1..1, "2");
    ledger.refuse(&first);
    ledger.refuse(&second);
    let refused = ledger.publish().refused;
    assert_eq!(refused, [first.revision, second.revision]);
    assert!(editor.receive(&ledger.publish()).is_none());
    assert_eq!(editor.0.text(), "424242");
}

#[test]
fn a_paste_can_be_refused_after_the_editor_moved_it_onto_a_new_text() {
    let mut ledger = Ledger::new(Some("old"));
    let mut editor = Editor::open(&ledger);
    let paste = editor.paste(3..3, "pasted");
    ledger.observe(Some("new"));
    // The editor makes the paste again before the app hears of the first one.
    let again = editor.receive(&ledger.publish()).unwrap();
    assert_eq!(again.text, "newpasted");
    ledger.refuse(&paste);
    assert!(!ledger.take(&again));
    assert!(editor.receive(&ledger.publish()).is_none());
    assert_eq!((editor.0.text().as_str(), ledger.text()), ("new", "new"));
}

#[test]
fn a_paste_that_the_app_takes_is_an_ordinary_edit() {
    let mut ledger = Ledger::new(Some("ab"));
    let mut editor = Editor::open(&ledger);
    let sent = editor.paste(1..1, "12");
    assert!(ledger.take(&sent));
    ledger.observe(Some("a12b"));
    assert!(editor.receive(&ledger.publish()).is_none());
    assert_eq!(editor.0.text(), "a12b");
    // The action wrote the field first, and the paste lands in that text.
    let sent = editor.paste(4..4, "!");
    ledger.observe(Some("new"));
    assert!(!ledger.take(&sent));
    let sent = editor.receive(&ledger.publish()).unwrap();
    assert!(ledger.take(&sent));
    assert_eq!(ledger.text(), "new!");
}

#[test]
fn enter_after_a_refused_paste_names_an_edit_that_the_app_has() {
    for late in [false, true] {
        let mut ledger = Ledger::new(Some("ab"));
        let mut editor = Editor::open(&ledger);
        let typed = editor.append("c");
        assert!(ledger.take(&typed));
        let sent = editor.paste(3..3, "xyz");
        if !late {
            assert_eq!(editor.0.submit(), sent.revision);
        }
        ledger.refuse(&sent);
        let written = editor.0.receive(&ledger.publish(), 100).unwrap();
        assert_eq!(written.submit, !late, "Enter goes again");
        assert_eq!(editor.0.submit(), ledger.applied());
        // The clear that follows does not submit a second time.
        ledger.observe(Some(""));
        assert!(!editor.0.receive(&ledger.publish(), 100).unwrap().submit);
        let next = editor.append("d");
        assert!(ledger.take(&next));
        assert_eq!(editor.0.submit(), ledger.applied());
    }
}

#[test]
fn only_a_refused_paste_alone_leaves_the_field_its_place() {
    let paste = || {
        let ledger = Ledger::new(Some("ab"));
        let mut editor = Editor::open(&ledger);
        let sent = editor.paste(1..2, "xyz");
        (ledger, editor, sent)
    };
    let (mut ledger, editor, sent) = paste();
    assert!(!editor.0.restores(&ledger.publish()));
    ledger.refuse(&sent);
    assert!(editor.0.restores(&ledger.publish()));
    // The app writes its own text, or the person types on.
    ledger.observe(Some("own"));
    assert!(!editor.0.restores(&ledger.publish()));
    let (mut ledger, mut editor, sent) = paste();
    editor.append("c");
    ledger.refuse(&sent);
    assert!(!editor.0.restores(&ledger.publish()));
}
