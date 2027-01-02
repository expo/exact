//! What the windows of an app come back with after it ended (LLP 1271.005 D17).
use super::*;
use crate::desktop::close_tests::window_tests::{self, painted, showing, until};
use crate::desktop::layers::tests::labelled;
use std::path::{Path, PathBuf};

const DRAFTS: &str = r#"routes nav:
  home "/"
  note "/note/:id":
    when signedIn else redirect home

component App:
  state signedIn = true
  state count = 0 restore
  state plain = 0
  action add:
    count = count + 1
    plain = plain + 1
  action open:
    openWindow(path("note", "1"), reuse=false)
  action leave:
    signedIn = false
    nav = reset(nav, path("home"))
  view:
    column:
      text `Page ${top(nav).url}`
      text `Count ${count} ${plain}`
      button "Add" press=add
      button "Open" press=open
      button "Sign out" press=leave
"#;

const NAME: &str =
    "desktop::windows::tests::returning::seeded_the_windows_of_an_app_come_back_on_a_display";

fn records(home: &Path) -> PathBuf {
    home.join("exact/apps/dev.exact.returns/windows")
}

fn labels(widget: &gtk4::Widget, shown: &mut Vec<String>) {
    shown.extend(
        widget
            .downcast_ref::<gtk4::Label>()
            .map(|l| l.text().into()),
    );
    for child in std::iter::successors(widget.first_child(), |w| w.next_sibling()) {
        labels(&child, shown);
    }
}

/// Each of `pages` opens with this count. No frame of it goes unseen, because the loop looks after
/// each pass that had nothing better to do.
async fn first(pages: &[(&str, &str)]) {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    for (page, count) in pages {
        loop {
            glib::timeout_future_with_priority(glib::Priority::LOW, Duration::ZERO).await;
            if let [window] = &showing(page)[..] {
                let mut shown = Vec::new();
                labels(window.upcast_ref(), &mut shown);
                assert!(
                    shown.iter().any(|text| text == count),
                    "not {count}: {shown:?}"
                );
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "no {page}");
        }
    }
    let open = Window::list_toplevels().len();
    assert_eq!(open, pages.len(), "other windows opened");
}

async fn saved(place: usize, count: Option<&str>) {
    let home = std::env::var_os("XDG_DATA_HOME").unwrap();
    let file = records(home.as_ref()).join(place.to_string());
    until(&format!("record {place} with {count:?}"), || {
        match (std::fs::read(&file), count) {
            (Ok(bytes), Some(count)) => String::from_utf8_lossy(&bytes).contains(count),
            (Err(_), None) => true,
            _ => false,
        }
    })
    .await;
}

/// Press a button of a page that is on the display. A guarded app drops an earlier press.
async fn press(page: &str, button: &str) {
    until(page, || showing(page).len() == 1).await;
    painted(&showing(page)[0]).await;
    window_tests::press(page, button).await;
}

async fn add(page: &str, then: &str) {
    press(page, "Add").await;
    let shown = || (showing(page).iter()).any(|w| labelled(w.upcast_ref(), then).is_some());
    until(then, shown).await;
}

fn close(page: &str) {
    showing(page)[0].close();
}

/// The session of the person ends, which closes no window.
fn killed() -> ! {
    std::process::exit(0)
}

async fn step(step: &str) {
    let (home, note) = ("Page /", "Page /note/1");
    match step {
        "one" => {
            first(&[(home, "Count 0 0")]).await;
            add(home, "Count 1 1").await;
            add(home, "Count 2 2").await;
            close(home);
        }
        "two" => {
            first(&[(home, "Count 2 0")]).await;
            press(home, "Open").await;
            first(&[(home, "Count 2 0"), (note, "Count 0 0")]).await;
            press(note, "Add").await;
            saved(1, Some("count=1")).await;
            killed()
        }
        "both" => {
            first(&[(home, "Count 2 0"), (note, "Count 1 0")]).await;
            close(home);
            saved(0, None).await;
            killed()
        }
        "last" => {
            first(&[(note, "Count 1 0")]).await;
            add(note, "Count 2 1").await;
            close(note);
        }
        "link" => {
            // The link goes before the page and the states of the window that comes back.
            first(&[(home, "Count 0 0")]).await;
            press(home, "Add").await;
            saved(1, Some("count=1")).await;
            press(home, "Open").await;
            add(note, "Count 1 1").await;
            add(note, "Count 2 2").await;
            saved(0, Some("count=2")).await;
            press(home, "Sign out").await;
            until("signed out", || !showing("Count 0 1").is_empty()).await;
            // The sign-out closes the note, and no record has a state from before it.
            saved(0, None).await;
            until("the states to end", || {
                let home = std::env::var_os("XDG_DATA_HOME").unwrap();
                let record = std::fs::read(records(home.as_ref()).join("1")).unwrap();
                !String::from_utf8_lossy(&record).contains("count=")
            })
            .await;
            killed()
        }
        "signed out" => {
            first(&[(home, "Count 0 0")]).await;
            add(home, "Count 1 1").await;
            close(home);
        }
        "another state" => {
            first(&[(home, "Count 1 0")]).await;
            close(home);
        }
        _ => panic!("{step}"),
    }
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_the_windows_of_an_app_come_back_on_a_display() {
    if let Ok(launch) = std::env::var("EXACT_TEST_LAUNCH") {
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            report(info);
            std::process::exit(1);
        }));
        let source = match &*launch {
            "another state" => DRAFTS.replace(
                "  state count",
                "  state more = \"\" restore\n  state count",
            ),
            _ => DRAFTS.to_owned(),
        };
        let plan = contract::compile(&source).unwrap();
        let root = tempfile::tempdir().unwrap();
        let id = r#"{"app": {"id": "dev.exact.returns", "name": "Returns"}}"#;
        std::fs::write(root.path().join("app.json"), id).unwrap();
        let app = api::describe(root.path(), &plan, false).unwrap();
        let entry = match &*launch {
            "link" => LaunchUrl::at("/"),
            _ => LaunchUrl::default(),
        };
        glib::MainContext::default().spawn_local(async move { step(&launch).await });
        return run::<false, _>(app, plan, entry, false, |_| Ok(())).unwrap();
    }
    let home = tempfile::tempdir().unwrap();
    for launch in [
        "one",
        "two",
        "both",
        "last",
        "link",
        "signed out",
        "another state",
    ] {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([NAME, "--exact", "--ignored", "--nocapture"])
            .env("XDG_DATA_HOME", home.path())
            .env("EXACT_TEST_LAUNCH", launch)
            .status()
            .unwrap();
        assert!(status.success(), "{launch}");
    }
}
