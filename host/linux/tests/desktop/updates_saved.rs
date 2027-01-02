//! A saved value belongs to the app, so it outlives the release that saved it (LLP 1231.000 D4).
use super::*;
use crate::desktop::close_tests::window_tests::{press, showing, until};
use crate::desktop::layers::tests::{alone, labelled};
use std::future::Future;

const COUNTER: &str = r#"component App:
  state count = 1 persist
  action add:
    count = count + 1
  view:
    column:
      text "Before"
      text `Count ${count}`
      button "Add" press=add
"#;

/// Wait for the window of `release`. Its first frame has `count`.
async fn opens(release: &str, count: &str) {
    until(release, || showing(release).len() == 1).await;
    let window = showing(release).remove(0);
    let shown = labelled(window.upcast_ref(), count).is_some();
    assert!(shown, "{release} opens without {count}");
}

/// Add one, see `count` and close the window.
async fn adds(release: &str, count: &str) {
    press(release, "Add").await;
    until(count, || showing(count).len() == 1).await;
    showing(count).remove(0).close();
}

/// Open the installed app once for each launch that `hand` waits for. `between` runs before each.
fn launched<H: Future<Output = ()> + 'static>(
    name: &str,
    (f, install): (Fixture, Installation),
    contents: &[u8],
    hand: impl FnOnce(Rc<Cell<u32>>) -> H,
    between: impl Fn(u32, &Fixture, &Installation),
) {
    let launches = Rc::<Cell<u32>>::default();
    let hand = hand(launches.clone());
    alone(&format!("updates::tests::saved::{name}"), hand, move |_| {
        drop(install);
        for launch in 1..=3 {
            launches.set(launch);
            let folder = &f.embedded.directory;
            let app = Installation::open(&bootstrap(&f), blob(contents), folder, f.dir.path())?;
            between(launch, &f, &app);
            app.run()?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_a_saved_value_survives_an_update_and_a_rollback() {
    let data = bytes_from_source("test.app", "Board", false, COUNTER);
    launched(
        "seeded_a_saved_value_survives_an_update_and_a_rollback",
        app(api::Provider::Plain, data.clone()),
        &data,
        |launches| async move {
            opens("Before", "Count 1").await;
            adds("Before", "Count 2").await;
            until("the update", || launches.get() == 2).await;
            opens("After", "Count 2").await;
            adds("After", "Count 3").await;
            until("the rollback", || launches.get() == 3).await;
            opens("Before", "Count 3").await;
            adds("Before", "Count 4").await;
        },
        |launch, f, install| match launch {
            2 => {
                let next = COUNTER.replace("Before", "After");
                renew(
                    f,
                    install,
                    &bytes_from_source("test.app", "Board", false, &next),
                );
            }
            // Two starts that end before they show a window select the installed release again.
            3 => (0..2).for_each(|_| drop(install.launch().unwrap())),
            _ => {}
        },
    );
}

#[cfg(feature = "signed-live")]
#[test]
#[ignore = "requires a GTK display"]
fn seeded_an_app_with_live_updates_opens_with_the_saved_value() {
    let source = handoff::SOURCE.replace("count = 0", "count = 0 persist");
    let data = handoff::package(&source, handoff::SLOTS).unwrap();
    launched(
        "seeded_an_app_with_live_updates_opens_with_the_saved_value",
        app(api::Provider::Live, data.clone()),
        &data,
        |launches| async move {
            for launch in 1..=3 {
                until("the next launch", || launches.get() == launch).await;
                opens("Morning", &format!("Count {}", launch - 1)).await;
                press("Morning", "Increment").await;
                let count = format!("Count {launch}");
                until(&count, || showing(&count).len() == 1).await;
                showing(&count).remove(0).close();
            }
        },
        |_, _, _| {},
    );
}
