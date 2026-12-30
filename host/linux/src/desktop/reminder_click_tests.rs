use super::*;
use crate::providers::{tests::private_log, Package};
use exact_module_schema::local;
use gtk4::{gio, glib, glib::Variant};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver as Calls};
use std::time::{Duration, Instant};
use std::{fs, path::Path};

const ID: &str = "org.example.clicks";
const LIMIT: Duration = Duration::from_secs(8);
const ORDINARY: &str = r#"use scheduleLocal, notificationclick, NotificationEvent from "PACKAGE"
routes nav:
  home "/":
    note "/notes/:id"
TYPES
component App:
  state heard = ""
  action receive(e: NotificationEvent):
    heard = `${heard}<${e.id},${e.title},${e.body},${e.action},${e.reply},${e.data}>`
    copyText(e.title)
  action post:
    scheduleLocal(id="gate", title="Visitor", body="Door")
  action route:
    scheduleLocal(id="note", title="Review", tapUrl=path("note", "42"))
  view:
    column notificationclick=receive:
      text `Heard ${heard}`
      text `Page ${top(nav).name}`
      button "Post" press=post
      button "Route" press=route
LIST
"#;
/// The window of another app, which has the focus when the person clicks.
const OTHER: &str = "another app";
const EVENT: &str = "<gate,Visitor,Door,,,{}>";

type Post = (String, BTreeMap<String, Variant>);

/// The desktop's side: the portal's calls, and the clicks of a person.
struct Desk {
    bus: gio::DBusConnection,
    calls: Calls<(String, Variant)>,
}

fn on_window<T: Send + 'static>(run: impl Fn(&gtk4::Window) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = channel();
    glib::MainContext::default().invoke(move || {
        let mut windows = gtk4::Window::list_toplevels().into_iter();
        let window = windows.find(|w| w.widget_name() != OTHER);
        let _ = tx.send(window.and_downcast::<gtk4::Window>().map(|w| run(&w)));
    });
    rx.recv_timeout(LIMIT).expect("the app has stopped")
}

fn find(from: &gtk4::Widget, wanted: &dyn Fn(&gtk4::Widget) -> bool) -> Option<gtk4::Widget> {
    if from.is_mapped() && wanted(from) {
        return Some(from.clone());
    }
    let mut children = std::iter::successors(from.first_child(), |w| w.next_sibling());
    children.find_map(|child| find(&child, wanted))
}

fn says(from: &gtk4::Widget, text: &str) -> bool {
    let label = |w: &gtk4::Widget| {
        w.downcast_ref::<gtk4::Label>()
            .is_some_and(|l| l.text() == text)
    };
    find(from, &label).is_some()
}

fn shows(text: String) -> bool {
    on_window(move |w| says(w.upcast_ref(), &text)).unwrap_or(false)
}

#[track_caller]
fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT, "no {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether the app's window has the time of this click, or of a later focus.
fn started_at(time: u32) -> bool {
    // Some window managers have the time on a window of its own.
    let read = r#"for window in $(xdotool search --name '^Clicks$'); do
        own=$(xprop -notype -id $window _NET_WM_USER_TIME_WINDOW | grep -o '0x.*')
        for id in $window $own; do xprop -notype -id $id _NET_WM_USER_TIME; done
    done"#;
    let output = std::process::Command::new("sh").args(["-c", read]).output();
    let output = String::from_utf8(output.unwrap().stdout).unwrap();
    let mut times = output
        .lines()
        .filter_map(|line| line.strip_prefix("_NET_WM_USER_TIME = "));
    times.any(|shown| shown.parse::<u32>().unwrap() >= time)
}

/// The action copies the title of its reminder.
#[track_caller]
fn copies() {
    let copied = |w: &gtk4::Window| {
        let content = w.clipboard().content()?;
        content.value(glib::Type::STRING).ok()?.get().ok()
    };
    until("copy", || {
        on_window(copied) == Some(Some("Visitor".to_owned()))
    });
    on_window(|w| w.clipboard().set_text(""));
}

#[track_caller]
fn heard(times: usize) {
    let text = format!("Heard {}", EVENT.repeat(times));
    until(&text, || shows(text.clone()));
}

impl Desk {
    /// Press a button of the page, and return the token of the reminder that it posts.
    fn post(&self, label: &'static str) -> String {
        until(label, || {
            on_window(move |window| {
                let named = |w: &gtk4::Widget| w.is::<gtk4::Button>() && says(w, label);
                let button = find(window.upcast_ref(), &named).and_downcast::<gtk4::Button>();
                button.inspect(|b| b.emit_clicked()).is_some()
            })
            .unwrap_or(false)
        });
        let (method, args) = self.calls.recv_timeout(LIMIT).unwrap();
        assert_eq!(method, "AddNotification");
        let (_, fields): Post = args.get().unwrap();
        assert_eq!(fields["default-action"].str(), Some("app.open-reminder"));
        fields["default-action-target"].str().unwrap().to_owned()
    }

    fn call(&self, to: &str, path: &str, interface: &str, method: &str, args: Variant) -> Variant {
        self.bus
            .call_sync(
                Some(to),
                path,
                interface,
                method,
                Some(&args),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                5000,
                gio::Cancellable::NONE,
            )
            .unwrap()
    }

    fn runs(&self) -> bool {
        let bus = "org.freedesktop.DBus";
        let args = (ID,).to_variant();
        let owned = self.call(bus, "/org/freedesktop/DBus", bus, "NameHasOwner", args);
        owned.get() == Some((true,))
    }

    /// Click a reminder while another window has the focus.
    #[track_caller]
    fn click_from_another_app(&self, token: &str, hidden: bool) {
        let (tx, rx) = channel();
        glib::MainContext::default().invoke(move || {
            let other = gtk4::Window::new();
            other.set_widget_name(OTHER);
            other.set_title(Some(OTHER));
            other.present();
            let _ = tx.send(glib::SendWeakRef::from(other.downgrade()));
        });
        let other = rx.recv_timeout(LIMIT).unwrap();
        until("focus", || {
            let focus = ["search", "--onlyvisible", "--name", OTHER, "windowfocus"];
            let asked = std::process::Command::new("xdotool").args(focus).status();
            asked.unwrap().success() && on_window(|w| w.is_active()) == Some(false)
        });
        on_window(move |w| w.set_visible(!hidden));
        self.click(token);
        copies();
        on_window(move |_| other.upgrade().unwrap().destroy());
    }

    /// Activate the app as the portal does, once the app owns its name. The token has the
    /// time of the click, by which an X11 desktop decides whether to give the focus.
    /// Return that time, as X11 counts it.
    fn click(&self, token: &str) -> u32 {
        until("app on the bus", || self.runs());
        let time = (glib::monotonic_time() / 1000) as u32;
        // X11 refuses a time ahead of the server's clock, which can lag by a tick.
        std::thread::sleep(Duration::from_millis(10));
        let activation = format!("click_TIME{time}");
        let platform = BTreeMap::from([("activation-token", activation.to_variant())]);
        let args = ("open-reminder", vec![token.to_variant()], platform).to_variant();
        let path = format!("/{}", ID.replace('.', "/"));
        let interface = "org.freedesktop.Application";
        self.call(ID, &path, interface, "ActivateAction", args);
        time
    }

    /// Time for a second delivery to show.
    fn rest(&self) {
        std::thread::sleep(Duration::from_millis(400));
        assert!(
            self.calls.try_recv().is_err(),
            "the app withdrew a reminder"
        );
    }

    fn close(&self) {
        on_window(|w| w.close());
    }
}

/// Serve the portal on a connection and a thread of its own.
fn desk() -> Desk {
    let (send, calls) = channel();
    let (ready, opened) = channel();
    std::thread::spawn(move || {
        let context = glib::MainContext::new();
        let serve = || {
            let address =
                gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE);
            let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
            let bus = gio::DBusConnection::for_address_sync(
                &address.unwrap(),
                flags,
                None,
                gio::Cancellable::NONE,
            )
            .unwrap();
            let node = gio::DBusNodeInfo::for_xml(
                r#"<node><interface name="org.freedesktop.portal.Notification">
                <method name="AddNotification"><arg type="s"/><arg type="a{sv}"/></method>
                <method name="RemoveNotification"><arg type="s"/></method></interface>
                <interface name="org.freedesktop.host.portal.Registry">
                <method name="Register"><arg type="s"/><arg type="a{sv}"/></method></interface></node>"#,
            )
            .unwrap();
            let objects: Vec<_> = node
                .interfaces()
                .iter()
                .map(|interface| {
                    let send = send.clone();
                    bus.register_object(crate::providers::notifications::PATH, interface)
                        .method_call(move |_, _, _, _, method, args, reply| {
                            if method != "Register" {
                                let _ = send.send((method.to_owned(), args));
                            }
                            reply.return_value(None);
                        })
                        .build()
                        .unwrap()
                })
                .collect();
            let named = ready.clone();
            let owner = gio::bus_own_name_on_connection(
                &bus,
                crate::providers::notifications::DESKTOP,
                gio::BusNameOwnerFlags::NONE,
                move |bus, _| named.send(bus).unwrap(),
                |_, _| {},
            );
            glib::MainLoop::new(Some(&context), false).run();
            drop((owner, objects));
        };
        context.with_thread_default(serve).unwrap();
    });
    let bus = opened.recv_timeout(LIMIT).unwrap();
    Desk { bus, calls }
}

/// Open the app as its executable does, and return when its window closes.
fn run(root: &Path, source: &str, service: bool) {
    let entry = root.join("app.contract");
    fs::write(&entry, source).unwrap();
    let compiled = contract::compile_path_ported_for_target(&entry, "linux").unwrap();
    let mut linked = api::providers::Linked::default();
    let plan = match compiled {
        contract::PortCompiled::Ordinary(plan, _) => plan,
        contract::PortCompiled::Collection(compiled) => {
            linked.collection = Some(compiled.envelope);
            linked.envelope().unwrap().unwrap().plan().clone()
        }
    };
    let app = linked.describe(root, &plan, false).unwrap();
    let data = api::encode(&app, &plan).unwrap();
    use sha2::{Digest, Sha256};
    let (app, plan) = api::providers::decode(&data, Sha256::digest(&data).into()).unwrap();
    let provider = include_bytes!("../providers/notifications.rs");
    let (release, schemas) = local::linux_providers(root, &plan, provider, |_| {
        Some(exact_pkg_notifications::schema())
    })
    .unwrap();
    let schema = serde_json::to_vec(&schemas[0]).unwrap();
    let release = serde_json::to_vec(&release).unwrap();
    let launch = Launch {
        flag: service.then(|| "--dbus".into()),
        ..Default::default()
    };
    Package::with_reminders(&schema, |package| {
        let linked = Linked {
            release: &release,
            packages: vec![package],
            factories: &[],
        };
        show_providers(app, plan, linked, launch)
    })
    .unwrap();
}

fn click_in_each_state(source: &str) {
    if let Some(log) = private_log() {
        // One line for each click on a used reminder.
        let line = "The reminder was used, replaced or has expired. Nothing ran.\n";
        assert_eq!(log.matches(line).count(), 3, "{log}");
        return;
    }
    let root = glib::user_data_dir().join("app");
    fs::create_dir(&root).unwrap();
    let package = exact_pkg_notifications::PACKAGE_ID;
    let source = source.replace("PACKAGE", package);
    let manifest = serde_json::json!({
        "app": {"id": ID, "name": "Clicks"},
        "packages": [package], "grants": ["notifications.deliver"]
    });
    fs::write(root.join("app.json"), manifest.to_string()).unwrap();
    let applications = glib::user_data_dir().join("applications");
    fs::create_dir_all(&applications).unwrap();
    let program = std::env::current_exe().unwrap();
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Clicks\nExec={}\nDBusActivatable=true\n",
        program.display()
    );
    fs::write(applications.join(format!("{ID}.desktop")), entry).unwrap();
    gtk4::init().unwrap();

    let desk = desk();
    let (left, exited) = channel();
    let person = std::thread::spawn(move || {
        let act = || {
            // Behind another window, then hidden. A second click with the same token does nothing.
            let first = desk.post("Post");
            desk.click_from_another_app(&first, false);
            heard(1);
            let second = desk.post("Post");
            desk.click_from_another_app(&second, true);
            until("window", || on_window(|w| w.is_visible()) == Some(true));
            heard(2);
            desk.click(&first);
            desk.click(&second);
            desk.rest();
            heard(2);
            // A path opens its page once and runs no action.
            let routed = desk.post("Route");
            desk.click(&routed);
            until("note", || shows("Page note".into()));
            desk.rest();
            heard(2);
            // The reminder outlives the app.
            let last = desk.post("Post");
            desk.close();
            until("exit", || !desk.runs());
            left.send(()).unwrap();
            let time = desk.click(&last);
            copies();
            assert!(started_at(time));
            heard(1);
            assert!(shows("Page home".into()));
            desk.click(&last);
            desk.rest();
            heard(1);
            desk.close();
        };
        // The app would run on without its person.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(act)).is_err() {
            std::process::exit(101);
        }
    });
    run(&root, &source, false);
    exited.recv_timeout(LIMIT).unwrap();
    run(&root, &source, true);
    person.join().unwrap();
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_a_reminder_click_runs_the_root_action_once() {
    click_in_each_state(&ORDINARY.replace("TYPES\n", "").replace("LIST\n", ""));
}

#[cfg(feature = "origin")]
#[test]
#[ignore = "requires a GTK display"]
fn seeded_a_reminder_click_runs_the_root_action_of_a_collection_once() {
    let types = "type Note = { id: string, title: string }\ncollection notes: Note key id origin:\n  order (id)";
    let list = "      list virtualized=true height=200 estimated-item-height=48:\n        for n in notes:\n          text n.title";
    click_in_each_state(&ORDINARY.replace("TYPES", types).replace("LIST", list));
}
