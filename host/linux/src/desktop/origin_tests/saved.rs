//! What a collection app opens with after it has ended (LLP 1231.000 D4).
use super::*;
use crate::desktop::close_tests::window_tests::{press, showing, until};
use crate::desktop::language::tests::TABLES;
use crate::desktop::layers::tests::{alone, labelled};
use std::future::Future;

const COUNTER: &str = r#"routes nav:
  home "/"
  more "/more"
type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)
component Counter:
  state count = 1 persist
  action add:
    count = count + 1
  action again:
    forget count
  action german:
    setLocale("de")
  action more:
    openWindow(path("more"), reuse=false)
  action leave:
    close()
  view:
    column:
      text `Page ${top(nav).url}`
      text `Count ${count}`
      text t("greeting", name="Exact")
      button "Add" press=add
      button "Again" press=again
      button "German" press=german
      button "More" press=more
      button "Leave" press=leave
      list virtualized=true height=100 estimated-item-height=24:
        for n in notes:
          text n.title height=24
"#;

/// The first page that `page` shows has `texts`.
async fn opens(page: &str, texts: [&str; 2]) {
    until(page, || showing(page).len() == 1).await;
    shows(page, texts);
}

#[track_caller]
fn shows(page: &str, texts: [&str; 2]) {
    let window = showing(page).remove(0);
    for text in texts {
        assert!(
            labelled(window.upcast_ref(), text).is_some(),
            "{page}: {text}"
        );
    }
}

async fn follows(page: &str, texts: [&str; 2]) {
    let all = || {
        let window = showing(page).pop();
        window.is_some_and(|w| texts.iter().all(|t| labelled(w.upcast_ref(), t).is_some()))
    };
    until(&format!("{page}: {texts:?}"), all).await;
}

/// Open `source` once for each launch that `hand` waits for.
fn launched<H: Future<Output = ()> + 'static>(
    name: &str,
    source: String,
    hand: impl FnOnce(Rc<Cell<u32>>) -> H,
) {
    let launches = Rc::<Cell<u32>>::default();
    let hand = hand(launches.clone());
    alone(
        &format!("origin::tests::saved::{name}"),
        hand,
        move |name| {
            let root = tempfile::tempdir().unwrap();
            for (file, text) in TABLES {
                let path = root.path().join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            for launch in 1..=3 {
                launches.set(launch);
                let (mut app, plan) = compiled(root.path(), &source);
                app.name.clone_from(&name);
                present::<false>(
                    app,
                    plan,
                    LaunchUrl::default(),
                    false,
                    true,
                    #[cfg(any(feature = "script", feature = "providers", feature = "app-code"))]
                    None,
                )?;
            }
            Ok(())
        },
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_a_collection_app_opens_with_the_saved_value_and_language() {
    let one = COUNTER
        .replacen(
            "  action more:\n    openWindow(path(\"more\"), reuse=false)\n",
            "",
            1,
        )
        .replacen("      button \"More\" press=more\n", "", 1);
    launched(
        "seeded_a_collection_app_opens_with_the_saved_value_and_language",
        one,
        |launches| async move {
            let page = "Page /";
            opens(page, ["Count 1", "Hello, Exact"]).await;
            press(page, "Add").await;
            press(page, "German").await;
            follows(page, ["Count 2", "Hallo, Exact"]).await;
            press(page, "Leave").await;
            until("the second launch", || launches.get() == 2).await;
            opens(page, ["Count 2", "Hallo, Exact"]).await;
            press(page, "Again").await;
            follows(page, ["Count 1", "Hallo, Exact"]).await;
            press(page, "Leave").await;
            until("the third launch", || launches.get() == 3).await;
            opens(page, ["Count 1", "Hallo, Exact"]).await;
            press(page, "Leave").await;
        },
    );
}

#[cfg(feature = "collection-windows")]
#[test]
#[ignore = "requires a GTK display"]
fn seeded_the_windows_over_a_collection_share_the_saved_value() {
    launched(
        "seeded_the_windows_over_a_collection_share_the_saved_value",
        COUNTER.into(),
        |launches| async move {
            let (home, more) = ("Page /", "Page /more");
            opens(home, ["Count 1", "Hello, Exact"]).await;
            press(home, "Add").await;
            follows(home, ["Count 2", "Hello, Exact"]).await;
            press(home, "More").await;
            opens(more, ["Count 2", "Hello, Exact"]).await;
            press(more, "Add").await;
            press(more, "German").await;
            follows(home, ["Count 3", "Hallo, Exact"]).await;
            press(home, "Leave").await;
            until("one window", || showing("Leave").len() == 1).await;
            press(more, "Add").await;
            follows(more, ["Count 4", "Hallo, Exact"]).await;
            press(more, "Leave").await;
            until("the second launch", || launches.get() == 2).await;
            opens(home, ["Count 4", "Hallo, Exact"]).await;
            press(home, "More").await;
            opens(more, ["Count 4", "Hallo, Exact"]).await;
            press(more, "Again").await;
            follows(home, ["Count 1", "Hallo, Exact"]).await;
            press(more, "Leave").await;
            until("one window", || showing("Leave").len() == 1).await;
            press(home, "Leave").await;
            until("the third launch", || launches.get() == 3).await;
            opens(home, ["Count 1", "Hallo, Exact"]).await;
            press(home, "Leave").await;
        },
    );
}
