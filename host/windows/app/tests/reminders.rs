//! Local reminders, with a stand-in for the part of Windows that shows them (LLP 1271.008 D14).
#![cfg(feature = "reminders")]
mod support;
use exact_module_schema::local;
use exact_windows::{Display, Program, Targets};
use exact_windows_api::{admit, describe, encode, Art};
use exact_windows_app::{
    check_linked,
    modules::{reminders::*, *},
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use support::*;

const APP: &str = r#"use scheduleLocal as post, cancelLocal from "PACKAGE"
routes nav:
  home "/":
    note "/notes/:id"
    inbox "/inbox"
component App:
  action remind:
    post(id="review", title="First", tapUrl="/notes/42")
  action twice:
    post(id="review", title="Second", tapUrl="/notes/42")
    post(id="review", title="Third", body="Due", tapUrl="/notes/43")
  action plain:
    post(id="plain", title="Plain")
  action clear:
    cancelLocal(id="review")
  action back:
    nav = back(nav)
  view:
    column:
      text (top(nav).name == "note" ? `Note ${top(nav).params.id}` : top(nav).name == "inbox" ? "Inbox" : "Start page")
      button "Remind" id="remind" press=remind
      button "Twice" id="twice" press=twice
      button "Plain" id="plain" press=plain
      button "Clear" id="clear" press=clear
      button "Back" id="back" press=back
"#;

/// Holds one toast per tag, as Windows does.
#[derive(Clone)]
struct Screen {
    toasts: Arc<Mutex<BTreeMap<String, (String, Click)>>>,
    changed: mpsc::Sender<()>,
}

impl Notifier for Screen {
    fn show(&mut self, _: &Context, tag: &str, xml: &str, click: Click) -> Result<(), String> {
        let mut toasts = self.toasts.lock().unwrap();
        toasts.insert(tag.into(), (xml.into(), click));
        self.changed.send(()).map_err(|e| e.to_string())
    }

    fn remove(&mut self, tag: &str) -> Result<(), String> {
        self.toasts.lock().unwrap().remove(tag);
        self.changed.send(()).map_err(|e| e.to_string())
    }
}

thread_local! {
    /// The provider of the page that this thread opens next.
    static NEXT: RefCell<Option<(Vec<u8>, Box<dyn Service>)>> = const { RefCell::new(None) };
}

fn open(service: Box<dyn Service>, start: &str) -> Page {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let package = exact_pkg_notifications::PACKAGE_ID;
    let manifest = format!(
        r#"{{"app":{{"id":"org.exact.notes","name":"Notes"}},"start_url":"{start}","packages":["{package}"],"grants":["notifications.deliver"]}}"#
    );
    fs::write(root.join("app.json"), manifest).unwrap();
    fs::write(root.join("app.contract"), APP.replace("PACKAGE", package)).unwrap();
    let compiled = contract::CompileSession::new()
        .compile_path_ported_for_target(&root.join("app.contract"), "windows")
        .unwrap_or_else(|errors| panic!("{}", contract::format_compile_errors(&errors)));
    let contract::PortCompiled::Ordinary(plan, _) = compiled else {
        panic!("the app has no collection")
    };
    let mut app = describe(root, false).unwrap();
    app.providers = Some("this build".into());
    let runner = admit(&plan, &app).unwrap();
    let bytes = encode(&app, &plan, &Art::default()).unwrap();
    let id = local::provider_ids(&plan).next().unwrap();
    let declared = exact_pkg_notifications::schema();
    let mut schema = local::reminder_provider(&plan, id, declared).unwrap();
    local::finish_selection(id, &mut schema).unwrap();
    NEXT.set(Some((serde_json::to_vec(&schema).unwrap(), service)));
    let packages = || {
        let (schema, service) = NEXT.take().expect("one provider for each page");
        Ok(vec![Package::linked(&schema, || service)?])
    };
    let linked = check_linked(&bytes, runner, link("this build", packages, |_| None));
    let (app, plan, page) = linked.unwrap();
    let program = Program::admit_with(plan, &app.start, &page).unwrap();
    Page::open(|wake| Display::start(&program, page, SIZE, 96, Targets::default(), wake).unwrap())
}

struct Reminded {
    page: Page,
    screen: Screen,
    changed: mpsc::Receiver<()>,
}

impl Reminded {
    fn open() -> Self {
        let (send, changed) = mpsc::channel();
        let screen = Screen {
            toasts: Arc::default(),
            changed: send,
        };
        let mut page = open(Box::new(Reminders(screen.clone())), "/");
        page.says("Start page");
        Self {
            page,
            screen,
            changed,
        }
    }

    /// Press a button that posts or cancels one reminder, and read the texts on screen.
    fn press(&mut self, button: &str) -> Vec<String> {
        click(&mut self.page.display, button);
        let limit = Duration::from_secs(20);
        self.changed.recv_timeout(limit).expect("no call");
        let toasts = self.screen.toasts.lock().unwrap();
        toasts.values().map(|(xml, _)| xml.clone()).collect()
    }

    /// Click a toast on a thread of the system, while the window is hidden.
    fn click(&mut self, tag: &str) {
        let toast = self.screen.toasts.lock().unwrap().remove(tag);
        let (_, click) = toast.unwrap();
        self.page.display.host.take_window();
        std::thread::spawn(click).join().unwrap();
    }
}

#[test]
fn seeded_the_last_post_of_an_id_stays_until_a_cancel() {
    let mut app = Reminded::open();
    let shown = app.press("remind");
    assert!(matches!(&shown[..], [one] if one.contains("<text>First</text>")));
    // Two posts in one action reach the system once.
    let shown = app.press("twice");
    assert!(
        matches!(&shown[..], [one] if one.contains("<text>Third</text><text>Due</text>")),
        "{shown:?}"
    );
    assert!(app.press("clear").is_empty());
    assert!(app.changed.try_recv().is_err());
}

#[test]
fn seeded_a_click_opens_its_page_once_and_shows_the_window() {
    let mut app = Reminded::open();
    app.press("remind");
    app.press("twice");
    app.click("review");
    app.page.says("Note 43");
    assert_eq!(app.page.display.host.take_window(), Some(true));
    click(&mut app.page.display, "back");
    app.page.says("Start page");
    send(&mut app.page.display, exact_windows::Input::Tick);
    app.page.says("Start page");
    assert_eq!(app.page.display.host.take_window(), None);
}

#[test]
fn seeded_a_click_without_a_page_only_shows_the_window() {
    let mut app = Reminded::open();
    app.press("remind");
    app.click("review");
    app.page.says("Note 42");
    click(&mut app.page.display, "back");
    app.page.says("Start page");
    app.press("plain");
    app.click("plain");
    app.page.says("Start page");
    assert_eq!(app.page.display.host.take_window(), Some(true));
}

/// Answers a post with the click of a toast that an earlier version of the app posted.
struct Earlier;

impl Service for Earlier {
    fn invoke(&mut self, context: &Context, name: &str, _: &Fields) -> Result<Json, String> {
        let page = match name {
            "cancelLocal" => "/archive/1",
            _ => "/notes/42",
        };
        context.opener()?.open(Some(page.into()));
        Ok(Json::Null)
    }
}

#[test]
fn seeded_a_click_for_a_removed_page_opens_the_apps_start_url() {
    let mut page = open(Box::new(Earlier), "/inbox");
    page.says("Inbox");
    click(&mut page.display, "remind");
    page.says("Note 42");
    page.display.host.take_window();
    click(&mut page.display, "clear");
    page.says("Inbox");
    assert_eq!(page.display.host.take_window(), Some(true));
}
