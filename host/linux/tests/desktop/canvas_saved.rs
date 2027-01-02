//! An app with a drawing opens with what it saved (LLP 1231.000 D4).
use super::*;

#[test]
#[ignore = "requires a GTK display"]
fn seeded_an_app_with_a_drawer_opens_with_the_saved_value() {
    use crate::desktop::close_tests::window_tests::{press, showing, until};
    use crate::desktop::layers::tests::alone;
    let source = r#"component App:
  state count = 1 persist
  action add:
    count = count + 1
  view:
    column:
      text `Count ${count}`
      button "Add" press=add
      if count > 9:
        canvas surface=chart(1) width=40 height=40
"#;
    let plan = contract::compile(source).unwrap();
    let opened = Rc::<Cell<u32>>::default();
    let launches = opened.clone();
    alone(
        "canvas::tests::saved::seeded_an_app_with_a_drawer_opens_with_the_saved_value",
        async move {
            for launch in 1..=3 {
                until("the next launch", || launches.get() == launch).await;
                until("the page", || showing("Add").len() == 1).await;
                let [before, after] = [launch, launch + 1].map(|n| format!("Count {n}"));
                assert_eq!(showing(&before).len(), 1, "launch {launch}");
                press("Add", "Add").await;
                until(&after, || showing(&after).len() == 1).await;
                showing(&after).remove(0).close();
            }
        },
        |name| {
            (1..=3).try_for_each(|launch| {
                opened.set(launch);
                show_window(name.clone(), plan.clone(), ())
            })
        },
    );
}
