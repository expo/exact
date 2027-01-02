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

#[test]
#[ignore = "requires a GTK display"]
fn seeded_the_windows_over_a_collection_come_back_together() {
    let launches = Rc::<Cell<u32>>::default();
    let records = Rc::<std::cell::OnceCell<PathBuf>>::default();
    let (count, folder) = (launches.clone(), records.clone());
    let hand = async move {
        let (home, note) = ("Page /", "Page /note/1");
        press(home, "Open").await;
        press(note, "Add").await;
        shows(home, &["/note/1 1"]).await;
        let folder = folder.get().unwrap();
        // The record of a window that closes first goes. Here the app ends with both of them.
        until("a record", || folder.join("0").exists()).await;
        std::fs::copy(folder.join("0"), folder.join("kept")).unwrap();
        press(home, "Leave").await;
        until("one window", || showing("Leave").len() == 1).await;
        press(note, "Leave").await;
        until("the next launch", || count.get() == 2).await;
        for page in [home, note] {
            shows(page, &["/note/1 1"]).await;
        }
        // The count of the note came back with it.
        press(note, "Add").await;
        shows(home, &["/note/1 2"]).await;
        press(home, "Leave").await;
        until("one window", || showing("Leave").len() == 1).await;
        press(note, "Leave").await;
    };
    alone(
        "origin::several::tests::seeded_the_windows_over_a_collection_come_back_together",
        hand,
        move |name| {
            let root = tempfile::tempdir().unwrap();
            let source = NOTES.replace("made = 0", "made = 0 restore");
            for launch in 1..3 {
                let (mut app, envelope) = compiled(root.path(), &source);
                app.name.clone_from(&name);
                let folder = records.get_or_init(|| data_dir(&app).unwrap().join("windows"));
                if launch == 2 {
                    std::fs::rename(folder.join("kept"), folder.join("0")).unwrap();
                }
                launches.set(launch);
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

fn copy(root: &std::path::Path) -> Arc<Shared> {
    let (app, envelope) = compiled(root, NOTES);
    let windows = ExactApp::new(envelope.plan().clone());
    Arc::new(Shared::new(app, windows, root.join("Origin")))
}

fn opens(shared: &Shared, channels: &worker::Channels) -> Result<bool, String> {
    let envelope = startup::packaged(&shared.app)?;
    let opened = shared.open(&mut Startup::new(channels, (540, 480)), envelope, false);
    opened.map(|store| store.is_some())
}

/// Another copy of the app holds the store. The window says so, and its Retry opens the store once
/// that copy has closed.
#[test]
fn seeded_the_first_window_can_retry_a_store_that_was_busy() {
    let root = tempfile::tempdir().unwrap();
    let (first, second) = (copy(root.path()), copy(root.path()));
    let (window, _pages) = channels(LaunchUrl::default(), false);
    assert_eq!(opens(&first, &window), Ok(true));
    let (window, mut pages) = channels(LaunchUrl::default(), false);
    let input = window.input.clone();
    let waiting = thread::spawn(move || {
        let opened = opens(&second, &window);
        second.end().and(opened)
    });
    let refusal = page(&mut pages).refusal.unwrap();
    first.end().unwrap();
    input.send(Action::Retry(refusal.id)).unwrap();
    assert_eq!(waiting.join().unwrap(), Ok(true));
}

/// Windows that come back together all ask for the store. One opens it, and the next one takes its
/// place if the person closes it first.
#[test]
fn seeded_windows_that_come_back_together_open_one_store() {
    let root = tempfile::tempdir().unwrap();
    let (held, shared) = (copy(root.path()), copy(root.path()));
    let (window, _pages) = channels(LaunchUrl::default(), false);
    assert_eq!(opens(&held, &window), Ok(true));

    // Start one more window and go on once `waiting` others wait for the one that opens the store.
    let start = |waiting| {
        let (channels, pages) = channels(LaunchUrl::default(), false);
        let (input, copy) = (channels.input.clone(), shared.clone());
        let opened = thread::spawn(move || opens(&copy, &channels));
        let end = Instant::now() + LIMIT;
        while shared.opener.lock().unwrap().as_ref().map(Vec::len) != Some(waiting) {
            assert!(Instant::now() < end, "not {waiting} windows wait");
            thread::sleep(Duration::from_millis(5));
        }
        (input, pages, opened)
    };
    let (first, mut pages, first_opened) = start(0);
    page(&mut pages).refusal.expect("the other copy is open");
    let (second, mut pages, second_opened) = start(1);
    let (third, mut quiet, third_opened) = start(2);
    third.send(Action::End).unwrap();
    assert_eq!(third_opened.join().unwrap(), Ok(false));
    assert!(quiet.try_recv().is_err(), "only one window asks");
    first.send(Action::End).unwrap();
    assert_eq!(first_opened.join().unwrap(), Ok(false));
    let refusal = page(&mut pages).refusal.expect("the next window asks");
    let (_fourth, mut quiet, fourth_opened) = start(1);
    held.end().unwrap();
    second.send(Action::Retry(refusal.id)).unwrap();
    assert_eq!(second_opened.join().unwrap(), Ok(true));
    assert_eq!(fourth_opened.join().unwrap(), Ok(true));
    assert!(quiet.try_recv().is_err(), "only one window asks");
    shared.end().unwrap();
}

/// Another window can send this one to a page before it shows the one that it came back with.
#[test]
fn a_page_asked_of_a_returning_window_goes_before_its_record() {
    let root = tempfile::tempdir().unwrap();
    let source = NOTES.replace("made = 0", "made = 0 restore");
    let first_page = |asked: Option<&str>| {
        let (app, envelope) = compiled(root.path(), &source);
        let (images, plan) = (app.images.clone(), envelope.plan());
        let returns = crate::returns::Returns::open(plan, || Ok(root.path().to_owned()));
        let windows = ExactApp::new(plan.clone());
        let shared = Arc::new(Shared::new(
            app,
            windows.clone(),
            root.path().join("Origin"),
        ));
        // Another window opened the store.
        let (other, _pages) = channels(LaunchUrl::default(), false);
        assert_eq!(opens(&shared, &other), Ok(true));

        let (mut channels, mut pages) = channels(LaunchUrl::default(), false);
        channels.record = Some(returns.unwrap().record(0, true, false));
        channels.port = Some(windows::Port::over(windows, plan));
        let input = channels.input.clone();
        let asked = asked.map(|url| Action::Open(0, url.into()));
        for action in [Action::Size(540, 480)].into_iter().chain(asked) {
            input.send(action).unwrap();
        }
        let copy = shared.clone();
        let ran = thread::spawn(move || {
            let font = text::Font {
                row: 20.,
                edges: 0.,
                slider: 0.,
                round: true,
                theme: Some(pango::FontDescription::from_string("Sans 12")),
            };
            copy.window::<false>(
                Default::default(),
                images,
                font,
                channels,
                false,
                #[cfg(any(feature = "script", feature = "providers", feature = "app-code"))]
                None,
            )
        });
        let shown = page(&mut pages).url;
        input.send(Action::End).unwrap();
        ran.join().unwrap().unwrap();
        shared.end().unwrap();
        shown
    };
    assert_eq!(first_page(Some("/note/1")), "/note/1");
    assert_eq!(first_page(None), "/note/1", "the record of the last run");
    assert_eq!(first_page(Some("/note/2")), "/note/2");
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
    let shared = Shared::new(app, windows.clone(), root.path().join("Origin"));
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
