use super::exercise_list_fixture;

#[test]
#[ignore = "samples a swiped card that turns in an offscreen AppKit window"]
fn a_swiped_card_turns_with_its_own_drag() {
    for worker in [false, true] {
        exercise_list_fixture(
            worker,
            "CardTurn",
            include_str!("../../../../apple/tool/tests/gestures/drag-turn/app.contract"),
            include_str!("CardTurn.swift"),
        );
    }
}
