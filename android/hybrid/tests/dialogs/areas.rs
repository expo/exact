//! A popover with a `position-area` and no `position-anchor` stands at the button that opened it.

use super::dialog_tests::{boot_popovers, pump_all};

const ABOVE: u32 = 1;
const BELOW: u32 = 2;
const LEFT: u32 = 3;
const RIGHT: u32 = 4;

#[test]
fn a_position_area_places_a_popover_at_the_button_that_opened_it() {
    let source = r#"component App:
  view:
    column direction="DIRECTION":
      button "Menu" popovertarget="menu" testId="open"
      column id="menu" popover="auto" role="menu" aria-label="Menu" AREA:
        button "Edit"
"#;
    let toward_start = "position-area=\"block-end span-inline-start\"";
    for (area, direction, place) in [
        (toward_start, "ltr", Some(BELOW | LEFT << 3)),
        (toward_start, "rtl", Some(BELOW | RIGHT << 3)),
        ("position-area=\"top\"", "ltr", Some(ABOVE)),
        ("position-area=\"none\"", "ltr", None),
        ("", "ltr", None),
    ] {
        let source = source.replace("AREA", area).replace("DIRECTION", direction);
        let (mut session, mut scene) = boot_popovers(&source);
        let button = scene.any_by_test_id("open")[0];
        let generation = scene.nodes[&button].generation;
        assert!(session.press(scene.revision, button, generation, 1));
        pump_all(&mut session, &mut scene);
        let tail = scene.dialogs.as_ref().unwrap();
        let [open] = tail.open_stack[..] else {
            panic!("{area}: {:?}", tail.open_stack)
        };
        let row = tail.dialogs.iter().find(|row| row.node == open).unwrap();
        let expected = place.map(|area| [0, button, area]);
        assert_eq!(row.place, expected, "{area} {direction}");
    }
}

#[test]
fn an_action_moves_an_open_panel_without_another_toggle() {
    let (mut session, mut scene) = boot_popovers(
        r#"
component App:
  state log = "Ready"
  action changed(e: ToggleEvent):
    log = log + " " + e.newState
  action openPopover:
    showPopover("info-popover", source="popover-anchor")
  action move:
    showPopover("info-popover", source="other")
  action hide:
    hidePopover("info-popover")
  action flip:
    togglePopover("info-popover", source="other")
  view:
    column padding=32 gap=16:
      button id="popover-anchor" "Popover" press=openPopover testId="first"
      text "Space" height=120
      button id="other" "Move" press=move testId="second"
      button "Toggle" press=flip testId="flip"
      text log testId="log"
      column id="info-popover" popover="manual" toggle=changed padding=8:
        button "Hide" press=hide testId="hide"
"#,
    );
    let mut log = String::from("Ready");
    for (now, (press, source, event)) in (1..).zip([
        ("first", Some("first"), " open"),
        ("second", Some("second"), ""),
        ("hide", None, " closed"),
        ("flip", Some("second"), " open"),
        ("flip", None, " closed"),
    ]) {
        let node = scene.any_by_test_id(press)[0];
        assert!(session.press(scene.revision, node, scene.nodes[&node].generation, now));
        pump_all(&mut session, &mut scene);
        let tail = scene.dialogs.as_ref().unwrap();
        assert_eq!(tail.open_stack.len(), usize::from(source.is_some()));
        if let Some(source) = source {
            let row = tail
                .dialogs
                .iter()
                .find(|row| row.node == tail.open_stack[0])
                .unwrap();
            assert_eq!(row.place.unwrap()[1], scene.any_by_test_id(source)[0]);
        }
        log.push_str(event);
        assert_eq!(
            scene.texts_under(scene.any_by_test_id("log")[0]).concat(),
            log
        );
    }
}
