use super::*;
use exact_core_plan::StyleColumn;
use exact_engine_api::Event;

fn text_engine(plan: &Plan, viewport: Viewport, column: StyleColumn) -> CoreEngine {
    let mut inputs = host(viewport);
    inputs.column = column;
    if column == StyleColumn::Ios {
        grouped::uikit(plan, inputs)
    } else {
        CoreEngine::new(plan, 1, inputs).unwrap()
    }
}

#[test]
fn accessibility_text_size_follows_the_ios_host_at_boot_and_on_both_resize_paths() {
    let plan = compile(
        r#"type Media = { accessibilityTextSize: bool }
component App:
  resource media = exactViewport() as shape Media
  action pin:
    setRootFontSize(16)
  view:
    column:
      text (media.accessibilityTextSize ? "large" : "standard") testId="size"
      button "Pin" testId="pin" press=pin
"#,
    );
    for column in [StyleColumn::Ios, StyleColumn::Web] {
        let mut sample = sample_at(390., 844.);
        sample.font = 28.;
        let mut engine = text_engine(&plan, sample.viewport(), column);
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        let large = if column == StyleColumn::Ios {
            "large"
        } else {
            "standard"
        };
        let mut check = |engine: &mut CoreEngine, expected| {
            sync_snapshot(engine, &mut scene);
            assert_eq!(node_text(engine, &scene, "size"), expected);
        };
        check(&mut engine, large);
        let node = node_id(&mut engine, "pin");
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        check(&mut engine, large);
        for full in [false, true] {
            for (font, expected) in [
                (23., "standard"),
                (27.99, "standard"),
                (28., large),
                (53., large),
                (17., "standard"),
            ] {
                sample.font = font;
                let result = if full {
                    engine.resize_with_sample(sample)
                } else {
                    engine.resize(sample.viewport())
                };
                assert_eq!(result, Verdict::Accepted);
                check(&mut engine, expected);
            }
        }
    }
}

#[test]
fn a_refused_change_keeps_the_last_dynamic_type_category() {
    // Large text wraps to twelve lines, exceeding the layout coordinate range.
    let plan = compile(
        r#"type Media = { accessibilityTextSize: bool }
component App:
  resource media = exactViewport() as shape Media
  view:
    text (media.accessibilityTextSize ? "abcdefghijkl" : "x") font-size=3000000 testId="size"
"#,
    );
    let mut sample = sample_at(390., 844.);
    let mut engine = grouped::uikit(&plan, host(sample.viewport()));
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(node_text(&mut engine, &scene, "size"), "x");
    let initial = engine.viewport_sample();
    sample.font = 28.;
    // A stale sample would skip refreshing the resource on the next attempt.
    for full in [false, false, true, true] {
        let verdict = if full {
            engine.resize_with_sample(sample)
        } else {
            engine.resize(sample.viewport())
        };
        assert_eq!(verdict, Verdict::CommitRefused);
        assert_eq!(engine.viewport_sample(), initial);
        assert!(engine.take_revision().unwrap().is_none());
    }
}

const SHEET: &str = r#"component App:
  view:
    column:
      button "Open" command="show-modal" commandfor="sheet" testId="open"
      dialog id="sheet" width="100%" testId="sheet":
        header testId="header":
          text "Another Agent" role="heading" aria-level=2 testId="title"
        column padding=20 testId="body":
          button "Close" command="close" commandfor="sheet" testId="close"
"#;

#[test]
fn plain_dialog_header_centres_its_heading_and_grows_with_text() {
    for detents in [
        "",
        #[cfg(exact_native)]
        "medium large",
        #[cfg(exact_native)]
        "240",
    ] {
        let source = if detents.is_empty() {
            SHEET.to_owned()
        } else {
            SHEET.replace(
                "dialog id",
                &format!("dialog navigationDetent=\"{detents}\" id"),
            )
        };
        let plan = compile(&source);
        let mut engine = grouped::uikit(&plan, host(sample_at(320., 568.).viewport()));
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        for (width, font) in [(320., 16.), (320., 53.), (280., 40.), (390., 17.)] {
            let mut sample = sample_at(width, 568.);
            sample.font = font;
            if font != 16. {
                assert_eq!(engine.resize(sample.viewport()), Verdict::Accepted);
            }
            sync_snapshot(&mut engine, &mut scene);
            let sheet = node_frame(&mut engine, &scene, "sheet");
            let header = node_frame(&mut engine, &scene, "header");
            let title = node_frame(&mut engine, &scene, "title");
            let body = node_frame(&mut engine, &scene, "body");
            #[cfg(exact_native)]
            if !detents.is_empty() {
                let id = node_id(&mut engine, "sheet");
                let (row, value) = scene.row::<exact_scene::Dialog>(id).unwrap();
                assert_eq!((row.kind, row.has_detents, value.as_str()), (1, 1, detents));
            }
            assert_eq!(header, (0., 0., width, (title.3 + 24.).max(56.)));
            assert_eq!(title.0 * 2. + title.2, width);
            assert_eq!(title.1 * 2. + title.3, header.3);
            assert!(title.0 >= 20.);
            assert_eq!(title.3 > 56., font >= 40.);
            let id = node_id(&mut engine, "title");
            let alignment = scene
                .row::<exact_scene::TextStyle>(id)
                .map(|(s, _)| s.alignment);
            assert_eq!(alignment, Some(2), "centre each line of the heading");
            assert_eq!(body.1, header.3);
            assert_eq!(sheet.3, body.1 + body.3);
        }
    }
}

#[test]
fn plain_dialog_header_survives_remount_and_respects_authored_layout() {
    let plan = compile(
        r#"style Custom:
  padding=7
component App:
  state visible = true
  action toggle:
    visible = !visible
  view:
    column:
      button "Toggle" press=toggle testId="toggle"
      if visible:
        dialog id="plain" width="100%":
          header:
            text "Title" role="heading" testId="plain"
        dialog id="custom" width="100%":
          header class=Custom:
            text "Title" role="heading" testId="custom"
        dialog id="actions" width="100%":
          header:
            text "Title" role="heading" testId="actions"
            button "Close" command="close" commandfor="actions"
"#,
    );
    for column in [StyleColumn::Ios, StyleColumn::Web] {
        let mut engine = text_engine(&plan, sample_at(320., 568.).viewport(), column);
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        for step in 0..3 {
            if step > 0 {
                let node = node_id(&mut engine, "toggle");
                assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
                assert_eq!(engine.run(), Verdict::Accepted);
            }
            sync_snapshot(&mut engine, &mut scene);
            if step == 1 {
                let title = engine
                    .sync(Question::Find {
                        test_id: "plain".into(),
                    })
                    .unwrap();
                assert!(matches!(title, Answered::Node(None)));
            } else {
                let mut frame = |name| node_frame(&mut engine, &scene, name);
                assert_eq!(frame("custom").0, 7.);
                assert_eq!(frame("actions").0, 0.);
                assert_eq!(frame("plain").0 >= 20., column == StyleColumn::Ios);
            }
        }
    }
}

/// UIKit's value cell puts the value beside the title where both fit, and below it where they do
/// not and at every accessibility text size. A view before the title keeps its width.
#[test]
fn a_grouped_value_moves_below_its_title_as_in_a_value_cell() {
    let title = "text \"Language\" testId=\"title\"";
    let value = "text \"English\" testId=\"value\"";
    let symbol = "image \"symbol:settings\" testId=\"lead\"";
    let tile = "column width=30 height=30 testId=\"lead\":\n            image \"symbol:settings\"";
    let long = "text \"Saturday, October 17, 2026 at 7:30 PM\" testId=\"value\"";
    let cut = "text \"A title that needs more than the whole line\" testId=\"title\" flex=1 white-space=\"nowrap\" overflow=\"hidden\" text-overflow=\"ellipsis\"";
    let chosen = "if true:\n            text \"English\" testId=\"value\"";
    for (parts, lead, fits) in [
        (vec![title, value], None, true),
        (vec![symbol, title, value], Some(24.), true),
        (vec![tile, title, value], Some(30.), true),
        (vec![title, long], None, false),
        (vec![title, chosen], None, true),
        (vec![cut, value], None, true),
    ] {
        let parts = parts.join("\n          ");
        let plan = compile(&format!(
            "component App:\n  view:\n    list listStyle=\"inset-grouped\":\n      section:\n        row requires=\"value-row\" testId=\"row\":\n          {parts}\n"
        ));
        for font in [17., 28., 53.] {
            let mut sample = sample_at(390., 844.);
            sample.font = font;
            let mut engine = text_engine(&plan, sample.viewport(), StyleColumn::Ios);
            engine.open("/").unwrap();
            let mut scene = Snapshot::default();
            sync_snapshot(&mut engine, &mut scene);
            let title = node_frame(&mut engine, &scene, "title");
            let value = node_frame(&mut engine, &scene, "value");
            if fits && font == 17. {
                assert!(
                    value.0 >= title.0 + title.2,
                    "beside at {font}: {parts} {title:?} {value:?}"
                );
            } else {
                assert!(
                    value.1 >= title.1 + title.3,
                    "below at {font}: {parts} {title:?} {value:?}"
                );
                assert_eq!(value.0, title.0, "{parts}");
            }
            if let Some(width) = lead {
                let lead = node_frame(&mut engine, &scene, "lead");
                assert!(lead.2 >= width, "{lead:?} at {font}: {parts}");
            }
        }
    }
}

/// Two texts in the author's own columns stay in them, a class's alignment holds for the pair, and
/// the Mac keeps a value beside its title.
#[test]
fn a_grouped_row_keeps_the_layout_its_author_gave_it() {
    let row = |attrs: &str, title: &str, value: &str, column: StyleColumn, font: f32| {
        let plan = compile(&format!(
            "style lined:\n  align-items=\"flex-start\"\nstyle boxy:\n  display=\"grid\"\ncomponent App:\n  view:\n    list listStyle=\"inset-grouped\":\n      section:\n        row{attrs}:\n          text \"Title\" testId=\"title\"{title}\n          text \"Value\" testId=\"value\"{value}\n"
        ));
        let mut sample = sample_at(390., 844.);
        sample.font = font;
        let mut engine = text_engine(&plan, sample.viewport(), column);
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        sync_snapshot(&mut engine, &mut scene);
        (
            node_frame(&mut engine, &scene, "title"),
            node_frame(&mut engine, &scene, "value"),
        )
    };
    let ios = StyleColumn::Ios;
    for font in [17., 28.] {
        let (title, value) = row("", " flex=1", " flex=1", ios, font);
        assert_eq!((title.2, title.1), (value.2, value.1), "halves at {font}");
        let (title, value) = row(" class=boxy", "", "", ios, font);
        assert_eq!((title.2, title.0), (value.2, value.0), "a grid at {font}");
    }
    let (title, value) = row(" class=lined", " font-size=34", "", ios, 17.);
    assert!(
        value.0 > title.0 && value.1 == title.1,
        "{title:?} {value:?}"
    );
    let long = " width=300";
    let (title, value) = row("", "", long, StyleColumn::Mac, 17.);
    assert!(value.0 >= title.0 + title.2, "{title:?} {value:?}");
}
