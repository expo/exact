use super::*;
use crate::desktop::close_tests::window_tests::{press, showing, until};
use crate::desktop::layers::tests::{alone, labelled};
use crate::desktop::origin::tests::{channels, compiled, page};

/// Each window names its rows after its own address and counts them.
const NOTES: &str = r#"routes nav:
  home "/"
  note "/note/:id"
type Note = {
  id: string,
  title: string,
}
collection notes: Note key id origin:
  order (id)
component Notebook:
  state made = 0
  action add:
    let next = made + 1
    made = next
    write notes.add(Note(title=`${top(nav).url} ${next}`))
  action open:
    openWindow(path("note", "1"), reuse=false)
  action show:
    openWindow(path("note", "2"), reuse=true)
  action leave:
    close()
  view:
    column:
      text `Page ${top(nav).url}`
      button "Add" press=add
      button "Open" press=open
      button "Show" press=show
      button "Leave" press=leave
      list virtualized=true height=300 estimated-item-height=24:
        for n in notes:
          row height=24:
            text n.title
"#;

async fn shows(page: &str, titles: &[&str]) {
    for title in titles {
        let shown = || {
            let windows = showing(page);
            windows.len() == 1 && labelled(windows[0].upcast_ref(), title).is_some()
        };
        until(&format!("{title} on {page}"), shown).await;
    }
}

async fn use_windows(launches: Rc<Cell<u32>>) {
    press("Page /", "Open").await;
    press("Page /note/1", "Add").await;
    press("Page /", "Add").await;
    for page in ["Page /", "Page /note/1"] {
        shows(page, &["/ 1", "/note/1 1"]).await;
    }
    // The window closes before the store has its edits.
    for _ in 0..3 {
        press("Page /note/1", "Add").await;
    }
    press("Page /note/1", "Leave").await;
    shows("Page /", &["/note/1 2", "/note/1 3", "/note/1 4"]).await;
    until("one window", || showing("Leave").len() == 1).await;

    // A window that opens later reads what the others saved. Its edit is theirs too.
    press("Page /", "Show").await;
    shows("Page /note/2", &["/ 1", "/note/1 4"]).await;
    press("Page /", "Show").await;
    press("Page /note/2", "Add").await;
    shows("Page /", &["/note/2 1"]).await;
    assert_eq!(showing("Leave").len(), 2, "the note opened again");

    // The last windows close with edits that the store does not have yet.
    press("Page /", "Add").await;
    press("Page /note/2", "Add").await;
    press("Page /", "Leave").await;
    press("Page /note/2", "Leave").await;
    until("the next launch", || launches.get() == 2).await;
    shows(
        "Page /",
        &[
            "/ 1",
            "/ 2",
            "/note/1 1",
            "/note/1 2",
            "/note/1 3",
            "/note/1 4",
            "/note/2 1",
            "/note/2 2",
        ],
    )
    .await;
    press("Page /", "Leave").await;
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_the_windows_over_a_collection_save_every_edit() {
    let launches = Rc::<Cell<u32>>::default();
    let count = launches.clone();
    alone(
        "origin::several::tests::seeded_the_windows_over_a_collection_save_every_edit",
        use_windows(launches),
        move |name| {
            let root = tempfile::tempdir().unwrap();
            for launch in 1..3 {
                count.set(launch);
                let (mut app, envelope) = compiled(root.path(), NOTES);
                app.name.clone_from(&name);
                run::<false>(
                    root.path().join("data"),
                    app,
                    envelope.plan(),
                    Default::default(),
                    LaunchUrl::default(),
                    false,
                    #[cfg(any(feature = "script", feature = "providers", feature = "app-code"))]
                    |_, _| None,
                )?;
            }
            Ok(())
        },
    );
}

/// Another copy of the app holds the store. The window says so, and its Retry opens the store once
/// that copy has closed.
#[test]
fn seeded_the_first_window_can_retry_a_store_that_was_busy() {
    let root = tempfile::tempdir().unwrap();
    let copy = || {
        let (app, envelope) = compiled(root.path(), NOTES);
        let shared = Shared {
            windows: ExactApp::new(envelope.plan().clone()),
            app: Arc::new(app),
            path: root.path().join("Origin"),
            store: Mutex::default(),
        };
        (shared, envelope)
    };
    let opens = |shared: &Shared, envelope, channels: &worker::Channels| {
        let mut startup = Startup::new(channels, (540, 480));
        shared
            .open(&mut startup, envelope, false)
            .map(|store| store.is_some())
    };
    let (first, envelope) = copy();
    let (window, _pages) = channels(LaunchUrl::default(), false);
    assert_eq!(opens(&first, envelope, &window), Ok(true));
    let (second, envelope) = copy();
    let (window, mut pages) = channels(LaunchUrl::default(), false);
    let input = window.input.clone();
    std::thread::scope(|scope| {
        let second = &second;
        let waiting = scope.spawn(move || {
            let opened = opens(second, envelope, &window);
            second.end().and(opened)
        });
        let refusal = page(&mut pages).refusal.unwrap();
        first.end().unwrap();
        input.send(Action::Retry(refusal.id)).unwrap();
        assert_eq!(waiting.join().unwrap(), Ok(true));
    });
}

/// A window that a sign-out retires while it starts opens no page, and the store still closes. The
/// window would refuse its address.
#[test]
fn a_window_retired_at_its_start_opens_no_page() {
    let root = tempfile::tempdir().unwrap();
    let (app, envelope) = compiled(root.path(), &guarded());
    let plan = envelope.plan().clone();
    let windows = ExactApp::new(plan.clone());
    let images = app.images.clone();
    let shared = Shared {
        windows: windows.clone(),
        app: Arc::new(app),
        path: root.path().join("Origin"),
        store: Mutex::default(),
    };
    let address = "not an address";
    let opens = |port| {
        let (mut window, mut pages) = channels(LaunchUrl::default(), false);
        window.port = Some(port);
        window.input.send(Action::Size(540, 480)).unwrap();
        let font = text::Font {
            row: 20.,
            edges: 0.,
            slider: 0.,
            round: true,
            theme: Some(pango::FontDescription::from_string("Sans 12")),
        };
        let shown = shared.window::<false>(
            Default::default(),
            images.clone(),
            font,
            window,
            false,
            #[cfg(any(feature = "script", feature = "providers", feature = "app-code"))]
            None,
        );
        assert!(pages.try_recv().is_err(), "the window shows a page");
        shown
    };
    assert!(opens(windows::Port::alone(address)).is_err());
    let retired = windows::Port::left_behind(windows, &plan, 2, address);
    assert_eq!(opens(retired), Ok(()));
    assert_eq!(shared.end(), Ok(()));
}

/// A sign-out with `reset` closes the other windows of an app with a route guard. What they saved
/// stays, and an address behind the guard opens nothing until the next sign-in.
const GUARDED: [(&str, &str); 4] = [
    (
        "  note \"/note/:id\"",
        "  note \"/note/:id\":\n    when known else redirect home",
    ),
    ("  state made = 0", "  state known = false\n  state made = 0"),
    (
        "  action leave:",
        "  action enter:\n    known = true\n    nav = go(nav, path(\"note\", \"1\"))\n  action end:\n    known = false\n    nav = reset(nav, \"/\")\n  action leave:",
    ),
    (
        "      button \"Leave\" press=leave",
        "      button \"Enter\" press=enter\n      button \"End\" press=end\n      button \"Leave\" press=leave",
    ),
];

fn guarded() -> String {
    let edit = |source: String, (from, to): &(&str, &str)| source.replacen(from, to, 1);
    GUARDED.iter().fold(NOTES.to_owned(), edit)
}

async fn use_guarded_windows() {
    // The guard of the new window reads the state of that window.
    press("Page /", "Open").await;
    until("the refused page", || showing("Page /").len() == 2).await;
    let [first, second] = &showing("Page /")[..] else {
        panic!("two windows");
    };
    let press_in = |window: &Window, button: &str| {
        let label = labelled(window.upcast_ref(), button).unwrap();
        let button = label.ancestor(Button::static_type()).unwrap();
        button.downcast::<Button>().unwrap().emit_clicked();
    };
    press_in(first, "Enter");
    shows("Page /note/1", &["Leave"]).await;
    assert_eq!(showing("Page /").len(), 1, "the guard let in both windows");
    press_in(second, "Enter");
    until("both notes", || showing("Page /note/1").len() == 2).await;

    // The second press waits for the frame of the first.
    press_in(first, "Add");
    press_in(first, "Add");
    let saved = || labelled(first.upcast_ref(), "/note/1 2").is_some();
    until("the saved note", saved).await;
    press_in(second, "End");
    until("one window", || showing("Leave").len() == 1).await;
    shows("Page /", &["/note/1 1", "/note/1 2"]).await;
    assert!(second.is_visible(), "the window that signed out stays");
    press_in(second, "Show");
    until("the refused page after the sign-out", || {
        showing("Page /").len() == 2
    })
    .await;
    for window in showing("Page /") {
        press_in(&window, "Leave");
    }
}

#[test]
#[ignore = "requires a GTK display"]
fn a_sign_out_closes_the_other_windows_over_a_guarded_collection() {
    alone(
        "origin::several::tests::a_sign_out_closes_the_other_windows_over_a_guarded_collection",
        use_guarded_windows(),
        move |name| {
            let root = tempfile::tempdir().unwrap();
            let (mut app, envelope) = compiled(root.path(), &guarded());
            app.name = name;
            run::<false>(
                root.path().join("data"),
                app,
                envelope.plan(),
                Default::default(),
                LaunchUrl::default(),
                false,
                #[cfg(any(feature = "script", feature = "providers", feature = "app-code"))]
                |_, _| None,
            )
        },
    );
}
