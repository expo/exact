//! `resize` in a collection, including a presenter without commands.
use super::*;

#[test]
fn seeded_collection_hears_the_first_size_once() {
    let saved = saved_by_controls(
        r#"  action sized(w: number, h: number):
    write notes.add(Note(title=`${w} by ${h}`, updatedAt=1))"#,
        // An inert box has a size too.
        r#"scroll width=40 height=20 padding=2 box-sizing="border-box" inert=true resize=sized:
          text "Mark""#,
        |list, input| {
            for next in 1..=2 {
                let shown = Action::Presented(list.receipt.id + next);
                input.send(shown).unwrap();
            }
        },
    );
    assert_eq!(saved, ["36 by 16"]);
}
