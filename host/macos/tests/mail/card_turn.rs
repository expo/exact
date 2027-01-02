use super::exercise_list_fixture;

#[test]
#[ignore = "samples a swiped card that turns in an offscreen AppKit window"]
fn a_swiped_card_turns_with_its_own_drag() {
    let card = include_str!("../../../../apple/tool/tests/gestures/drag-turn/app.contract");
    let source = format!(
        r#"keyframes turn:
  from rotate="0deg" scale=1
  to rotate="18deg" scale=1.2
{}"#,
        card.replace(
            "          row testId",
            r#"          box testId="tilted" width=120 height=80 transform="perspective(800px) rotateY(6deg)" animation="turn 1s linear both" animation-timeline="--grade" animation-range="0px 90px"
          row testId"#,
        )
    );
    for worker in [false, true] {
        exercise_list_fixture(worker, "CardTurn", &source, include_str!("CardTurn.swift"));
    }
}
