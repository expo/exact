//! Where the native editors draw a range of their text, as `rangeFrame` hears it
//! (LLP 1258.001 D3.1).
use super::selection::Shown;
use super::*;
use native::ranges::reader;

type Pages = futures_channel::mpsc::UnboundedReceiver<Result<Frame, String>>;

fn next(pages: &mut Pages) -> Option<Frame> {
    let page = glib::MainContext::default().block_on(futures_util::StreamExt::next(pages));
    page.map(Result::unwrap)
}

/// Ask as a worker does, from its own thread.
fn ask(shown: &Shown, start: u32, end: u32) -> Option<[f64; 4]> {
    let (send, mut pages) = unbounded();
    let field = [shown.field.node, shown.field.generation];
    thread::scope(|scope| {
        let worker = scope.spawn(move || reader(send)(field, [start, end]));
        let ask = next(&mut pages).and_then(|f| f.ranges).unwrap();
        ask.answer(&shown.widgets);
        worker.join().unwrap()
    })
}

fn field(kind: &str, value: &str) -> Shown {
    let source = format!(
        "component Draft:\n  view:\n    column:\n      {kind} value=\"{value}\" aria-label=\"Draft\" id=\"draft\" height=80\n"
    );
    let plan = contract::compile(&source).unwrap();
    let host = Host::boot_product(plan, "/", (), (), (260, 260), api::desktop_links()).unwrap();
    let shown = Shown::new(replies(host, [Action::End]).swap_remove(0).controls);
    semantics::wait_for_focus(&shown.window);
    shown
}

fn near(left: f64, right: f64, what: &str) {
    assert!((left - right).abs() <= 1.5, "{what}: {left} is not {right}");
}

/// The left and right edges of the character at `at` in a line of its own.
fn edges(shown: &Shown, text: &str, at: usize) -> [f64; 2] {
    let layout = shown.editor.create_pango_layout(Some(text));
    let index = text.char_indices().nth(at).unwrap().0;
    let r = layout.index_to_pos(index as i32);
    let ends = [r.x(), r.x() + r.width()].map(|x| f64::from(x) / f64::from(pango::SCALE));
    [ends[0].min(ends[1]), ends[0].max(ends[1])]
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_range_after_an_emoji_encloses_its_characters() {
    // The two letters in the middle of the second text run from right to left.
    for (text, offsets, chars) in [
        ("a\u{1f600} two", 4..7, 3..6),
        ("ab\u{5d0}\u{5d1}cd", 2..3, 2..3),
        ("ab\u{5d0}\u{5d1}cd", 1..3, 1..3),
    ] {
        for kind in ["input", "textarea"] {
            let shown = field(kind, text);
            let what = format!("{kind} {text} {offsets:?}");
            let start = ask(&shown, 0, 0).unwrap();
            let found = ask(&shown, offsets.start, offsets.end).unwrap();
            let each = chars.clone().map(|at| edges(&shown, text, at));
            let [left, right] = each
                .reduce(|p, q| [p[0].min(q[0]), p[1].max(q[1])])
                .unwrap();
            near(found[0] - start[0], left, &what);
            near(found[2], right - left, &what);
            assert_eq!((start[1], start[3]), (found[1], found[3]), "{what}");
            assert!(start[2] == 0. && found[3] > 8., "{what}");
            if text.contains('t') {
                let end = ask(&shown, offsets.end, offsets.end).unwrap();
                near(found[0] + found[2], end[0], &what);
            }
            shown.window.close();
        }
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_range_follows_its_lines_through_scrolling() {
    let lines: String = (10..40).map(|n| format!("\u{1f600} {n}\\n")).collect();
    let shown = field("textarea", &lines);
    let view = shown.editor.downcast_ref::<gtk4::TextView>().unwrap();
    // Each line has six units: the emoji, a space, two digits and the line feed.
    let at = |line: u32| ask(&shown, line * 6 + 3, line * 6 + 5).unwrap();
    let (first, second) = (at(0), at(1));
    let step = second[1] - first[1];
    assert!(step > 8.);
    let both = ask(&shown, 3, 11).unwrap();
    near(both[3], step + second[3], "two lines");
    let scroll = view.vadjustment().unwrap();
    scroll.set_value(120.);
    shown.sync();
    assert_eq!(scroll.value(), 120.);
    // The first line has left the field and still counts.
    near(at(0)[1], first[1] - 120., "a line out of sight");
    near(at(12)[1], first[1] + 12. * step - 120., "a line in sight");
    shown.window.close();
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_range_that_a_field_does_not_show_is_unavailable() {
    for kind in ["input", "textarea"] {
        let shown = field(kind, "a\u{1f600}b");
        assert!(ask(&shown, 0, 4).is_some(), "{kind}");
        assert_eq!(ask(&shown, 4, 5), None, "{kind}: past the end");
        assert_eq!(ask(&shown, 2, 4), None, "{kind}: inside the emoji");
        // GTK draws marked text at the caret, which moves what follows.
        shown.editor.emit_by_name::<()>(
            "move-cursor",
            &[&gtk4::MovementStep::BufferEnds, &-1i32, &false],
        );
        let marked = |text: &str| {
            shown.editor.emit_by_name::<()>("preedit-changed", &[&text]);
        };
        marked("\u{6728}");
        assert!(ask(&shown, 0, 0).is_some(), "{kind}: at the caret");
        assert_eq!(ask(&shown, 0, 1), None, "{kind}: after marked text");
        marked("");
        settle_composition();
        assert!(ask(&shown, 0, 1).is_some(), "{kind}: marked text is gone");
        shown.window.set_visible(false);
        assert_eq!(ask(&shown, 0, 1), None, "{kind}: hidden");
        shown.window.close();
    }
    let secret = field("input type=\"password\"", "tea");
    assert_eq!(ask(&secret, 0, 1), None, "a password");
    secret.window.close();
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_range_over_wrapped_lines_encloses_each_character() {
    for text in ["one and two ", "one \u{5d0}\u{5d1}\u{5d2} two "] {
        let text = text.repeat(12);
        let shown = field("textarea", &text);
        for [start, end] in [[0, text.chars().count() as u32], [7, 90]] {
            let found = ask(&shown, start, end).unwrap();
            let each = (start..end).map(|at| {
                let [x, y, w, h] = ask(&shown, at, at + 1).unwrap();
                [x, y, x + w, y + h]
            });
            let [x, y, right, bottom] = each
                .reduce(|p, q| {
                    [
                        p[0].min(q[0]),
                        p[1].min(q[1]),
                        p[2].max(q[2]),
                        p[3].max(q[3]),
                    ]
                })
                .unwrap();
            for (part, all) in found.into_iter().zip([x, y, right - x, bottom - y]) {
                near(part, all, &format!("{text} {start}..{end}"));
            }
            assert!(found[3] > 40., "{text} has wrapped");
        }
        shown.window.close();
    }
}

/// A press asks the window through the worker, and the app shows the answer. A question that the
/// window drops, as it does when it closes, does not hold the worker.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_range_reaches_the_action_that_asks() {
    let plan = || {
        contract::compile(
            r#"component Draft:
  state seen = ""
  action look:
    let r = rangeFrame("draft", 4, 7)
    seen = `${r.unavailable} ${r.x} ${r.y} ${r.width} ${r.height};`
  view:
    column:
      button "Look" press=look testId="look"
      text seen
      textarea value="a😀 two" aria-label="Draft" id="draft" height=80
"#,
        )
        .unwrap()
    };
    let links = api::desktop_links();
    let host: Host = Host::boot_product(plan(), "/", (), (), (260, 260), links).unwrap();
    let look = target(&host, "look");
    for answers in [true, false] {
        let (send, mut pages) = unbounded();
        let worker = thread::spawn(move || {
            let actions = [Action::Size(260, 260), Action::Presented(1)];
            let rest = [Action::Press(look), Action::Presented(2), Action::End];
            let actions = actions.into_iter().chain(rest);
            worker_frames(Options::default(), actions, |mut channels| {
                channels.frames = send;
                let font = text::Font {
                    row: 20.,
                    edges: 0.,
                    slider: 0.,
                    round: true,
                    theme: None,
                };
                let open = |_: &exact_plan::Plan| Ok((api::Images::default(), (), ()));
                work::<false, _, ()>(plan(), false, Default::default(), open)(font, channels)
            })
            .map(drop)
        });
        let (mut shown, mut expected, mut seen) = (None, None, String::new());
        while let Some(frame) = next(&mut pages) {
            if let Some(question) = frame.ranges {
                if answers {
                    let shown = shown.as_ref().unwrap();
                    expected = ask(shown, 4, 7);
                    question.answer(&shown.widgets);
                }
                continue;
            }
            let said = |c: &&Control| c.title.ends_with(';');
            if let Some(c) = frame.controls.iter().find(said) {
                seen = c.title.clone();
            }
            if shown.is_none() {
                let window = Shown::new(frame.controls);
                semantics::wait_for_focus(&window.window);
                shown = Some(window);
            }
        }
        worker.join().unwrap().unwrap();
        assert_eq!(expected.is_some(), answers);
        let [x, y, width, height] = expected.unwrap_or_default();
        assert_eq!(seen, format!("{} {x} {y} {width} {height};", !answers));
        shown.unwrap().window.close();
    }
}
