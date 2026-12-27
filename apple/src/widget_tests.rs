use super::*;
use crate::tests::{presented, Measured};

#[test]
fn a_ticking_time_names_its_instant_and_a_fixed_one_does_not() {
    let source = r#"component App:
  view:
    column:
      time datetime=1700000300000 format="countdown"
      time datetime=1700000300000 format="timer"
      time datetime=1700000300000 format="relative"
      time datetime=1700000300000 format="date-medium"
      time datetime=1700000300000
      text "Plain"
"#;
    let plan = contract::compile(source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 905, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let shown = presented(&mut session);
    let texts = shown.texts.iter().map(|row| row.node);
    let raw = std::ptr::from_mut(&mut session).cast();
    let mut read = Vec::new();
    for node in texts {
        let mut instant = 0.;
        let kind = unsafe { exact_widget_time(raw, node, &raw mut instant) };
        read.push((kind, instant));
    }
    let instant = 1_700_000_300_000.;
    assert_eq!(
        read,
        [
            (3, instant),
            (2, instant),
            (1, instant),
            (0, instant),
            (0, instant),
            (0, 0.)
        ]
    );
}

/// Whether each text settles in the slot, and what the slot then holds.
fn settled(slot: &str, texts: &[&str]) -> Vec<(bool, String)> {
    let source = format!(
        "type Props = {{ title: string, at: number? }}\ncomponent App:\n  state {slot} = Props(title=\"Preview\", at=none)\n  view:\n    text {slot}.title\n"
    );
    let plan = contract::compile(&source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 906, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let raw = std::ptr::from_mut(&mut session).cast();
    let settle = |saved: &&str| {
        let settled = unsafe { exact_widget_settle(raw, saved.as_ptr(), saved.len()) };
        let value = session.engine().unwrap().engine.slot_by_name(slot);
        (settled, format!("{value:?}"))
    };
    texts.iter().map(settle).collect()
}

#[test]
fn saved_props_replace_the_preview_and_others_do_not() {
    let tea = r#"["{title:s,at:?n,}",["Tea",3]]"#;
    let all = settled(
        "snapshot_props",
        &[tea, r#"["{title:s,}",["Milk"]]"#, "", "[1"],
    );
    assert!(all[0].0 && all[0].1.contains("Tea"), "{all:?}");
    for other in &all[1..] {
        assert_eq!(*other, (false, all[0].1.clone()));
    }
}

/// ActivityKit keeps the fields of a state by name, in any order.
#[test]
fn the_state_of_an_activity_is_its_json() {
    let tea = r#"{"at":3,"title":"Tea"}"#;
    let all = settled(
        "snapshot_state",
        &[tea, r#"{"title":"Milk"}"#, r#"{"title":1,"at":null}"#, "{"],
    );
    assert!(all[0].0 && all[0].1.contains("Tea"), "{all:?}");
    for other in &all[1..] {
        assert_eq!(*other, (false, all[0].1.clone()));
    }
}
