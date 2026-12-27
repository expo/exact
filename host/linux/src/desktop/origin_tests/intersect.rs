//! Observers in a collection, including a presenter without commands.
use super::*;

#[test]
fn seeded_collection_hears_an_element_in_view_once() {
    let saved = saved_by_controls(
        r#"  action seen(e: IntersectionObserverEntry):
    write notes.add(Note(title=`${e.isIntersecting ? "in" : "out"} ${e.intersectionRatio}`, updatedAt=1))"#,
        // An inert box is in view too.
        r#"column width=40 height=20 inert=true intersect=seen:
          text "Mark""#,
        |list, input| {
            let shown = Action::Presented(list.receipt.id + 1);
            input.send(shown).unwrap();
        },
    );
    assert_eq!(saved, ["in 1"]);
}

#[test]
fn seeded_collection_rechecks_the_next_observer_after_a_layout_change() {
    let saved = saved_by_controls(
        r#"  state shifted = false
  action shift(e: IntersectionObserverEntry):
    shifted = true
  action seen(e: IntersectionObserverEntry):
    write notes.add(Note(title=(e.isIntersecting ? "in" : "out"), updatedAt=1))"#,
        r#"column height=60 overflow="hidden":
          view height=(shifted ? 80 : 20) flex-shrink=0 intersect=shift
          view height=20 flex-shrink=0 intersect=seen"#,
        |list, input| {
            for next in 1..=3 {
                input
                    .send(Action::Presented(list.receipt.id + next))
                    .unwrap();
            }
        },
    );
    assert_eq!(saved, ["out"]);
}
