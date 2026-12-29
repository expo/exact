//! The children that a page gives to a view with a `slot` (`LLP 1172.008.003` D5).

use super::viewport;
use super::wire::Mirror;
use exact_android::{FixedMeasure, Session, FLAG_DIALOG_ROOT};
use exact_engine_api::{SafeAreaInsets, Verdict};

const APP: &str = r#"use glass-card from "local/card"
component App:
  state more = true
  action toggle:
    more = !more
  view:
    column:
      glass-card title="Total" width=220 testId="card":
        column testId="first":
          button "Toggle" testId="toggle" press=toggle width="100%" aspect-ratio=2.5
        if more:
          box testId="last" height=25
      box testId="after" height=10
"#;

fn compile() -> Vec<u8> {
    let app = std::env::temp_dir().join(format!("exact-android-slots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&app);
    let card = app.join("modules/card");
    std::fs::create_dir_all(&card).unwrap();
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"example.card","name":"Card"},"packages":["local/card"]}"#,
    )
    .unwrap();
    std::fs::write(app.join("app.contract"), APP).unwrap();
    std::fs::write(
        card.join("module.contract"),
        "module:\n  view glass-card:\n    prop title: string\n    slot\n",
    )
    .unwrap();
    let plan = contract::compile_path(&app.join("app.contract"));
    std::fs::remove_dir_all(&app).unwrap();
    plan.unwrap().encode()
}

#[test]
fn a_slotted_child_is_its_own_root_and_takes_the_offered_width() {
    let insets = SafeAreaInsets::default();
    let mut session = Session::boot(&compile(), 1, viewport(), insets, FixedMeasure).unwrap();
    let mut mirror = Mirror::default();
    mirror.apply(&session.take_and_acknowledge_delta().unwrap());
    let node = |m: &Mirror, id: &str| m.any_by_test_id(id)[0];
    let ids = ["card", "first", "toggle", "last", "after"].map(|id| node(&mirror, id));
    let [card, first, toggle, last, _] = ids;
    assert_eq!(mirror.nodes[&card].children, [first, last]);
    let own = ids.map(|id| mirror.nodes[&id].flags & FLAG_DIALOG_ROOT != 0);
    assert_eq!(own, [false, true, false, true, false]);

    let size = |m: &Mirror, id| (m.nodes[&id].frame[2], m.nodes[&id].frame[3]);
    assert_eq!(size(&mirror, first), (220., 88.));
    let generation = mirror.nodes[&first].generation;
    assert_eq!(
        session.offer_slot(first, generation, Some(100.)),
        Verdict::Accepted
    );
    mirror.apply(&session.take_and_acknowledge_delta().unwrap());
    assert_eq!(size(&mirror, first), (100., 40.));
    assert_eq!(size(&mirror, last), (220., 25.));
    assert_eq!(
        session.offer_slot(first, generation, Some(100.)),
        Verdict::Idle
    );
    assert_eq!(
        session.offer_slot(first, generation + 1, Some(80.)),
        Verdict::StaleGeneration
    );

    assert!(session.press(mirror.revision, toggle, mirror.nodes[&toggle].generation, 1));
    mirror.apply(&session.take_and_acknowledge_delta().unwrap());
    assert_eq!(mirror.nodes[&card].children, [first]);
    assert_eq!(
        session.offer_slot(first, generation, None),
        Verdict::Accepted
    );
    mirror.apply(&session.take_and_acknowledge_delta().unwrap());
    assert_eq!(size(&mirror, first), (220., 88.));
}
