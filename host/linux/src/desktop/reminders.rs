//! An installed app exports the action. An uninstalled build receives the portal signal.
use super::*;
use crate::providers::notifications::{self, DESKTOP, INTERFACE, PATH};
use gtk4::gio;
use std::path::PathBuf;

pub(super) fn open(engine: &mut impl exact_engine_api::Engine, url: &str) {
    if let Err(refusal) = engine.open(url) {
        eprintln!("Could not open the reminder. {}", refusal.fix);
    }
}

enum Request {
    Present,
    Open(String, Option<String>),
}

pub(super) struct Receiver {
    directory: PathBuf,
    requests: futures_channel::mpsc::UnboundedReceiver<Request>,
    app: Option<gio::Application>,
    signal: Option<gio::SignalSubscription>,
}

impl Receiver {
    pub fn register(
        app: &api::App,
        plan: &exact_plan::Plan,
        entry: &mut LaunchUrl,
        service: bool,
    ) -> Result<Option<Self>, String> {
        let directory = data_dir(app)?;
        let (send, requests) = unbounded();
        let mut receiver = Self {
            directory,
            requests,
            app: None,
            signal: None,
        };
        if notifications::installed(&receiver.directory) {
            let application = gio::Application::new(Some(&app.id), gio::ApplicationFlags::empty());
            let action = gio::SimpleAction::new("open-reminder", Some(glib::VariantTy::STRING));
            let open = send.clone();
            action.connect_activate(move |_, value| {
                if let Some(token) = value.and_then(|v| v.str()) {
                    let _ = open.unbounded_send(Request::Open(token.into(), None));
                }
            });
            application.add_action(&action);
            application.connect_activate(move |_| {
                let _ = send.unbounded_send(Request::Present);
            });
            application
                .register(gio::Cancellable::NONE)
                .map_err(|e| e.to_string())?;
            if application.is_remote() {
                if entry.explicit() {
                    return Err("Close the running Linux app before launching with --url.".into());
                }
                if !service {
                    application.activate();
                }
                return Ok(None);
            }
            receiver.app = Some(application);
        } else if service {
            return Err("Install the matching Linux desktop file before D-Bus activation.".into());
        } else if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
            let id = bus.subscribe_to_signal(
                Some(DESKTOP),
                Some(INTERFACE),
                Some("ActionInvoked"),
                Some(PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |signal| {
                    let Some((id, action, params)) =
                        signal
                            .parameters
                            .get::<(String, String, Vec<glib::Variant>)>()
                    else {
                        return;
                    };
                    if let ("open-reminder", [value]) = (action.as_str(), params.as_slice()) {
                        if let Some(token) = value.str() {
                            let _ = send.unbounded_send(Request::Open(token.into(), Some(id)));
                        }
                    }
                },
            );
            receiver.signal = Some(id);
        }
        if service {
            let initial = glib::MainContext::default().block_on(async {
                let limit = glib::timeout_future(std::time::Duration::from_secs(10));
                match select(Box::pin(receiver.next()), limit).await {
                    Either::Left((request, _)) => request,
                    Either::Right(_) => None,
                }
            });
            match initial {
                Some(Some(url)) => {
                    let destination = LaunchUrl::reminder(&url);
                    if destination.check(plan).is_ok() {
                        *entry = destination;
                    } else {
                        eprintln!("The reminder page is unavailable. Opening the start page.");
                    }
                }
                Some(None) => {}
                None => return Ok(None),
            }
        }
        Ok(Some(receiver))
    }

    async fn next(&mut self) -> Option<Option<String>> {
        loop {
            let Request::Open(token, id) = self.requests.next().await? else {
                return Some(None);
            };
            let directory = self.directory.clone();
            if let Some(url) = gio::spawn_blocking(move || {
                notifications::consume(&directory, &token, id.as_deref())
            })
            .await
            .ok()?
            {
                return Some(Some(url));
            }
        }
    }

    pub fn listen(mut self, window: &Window, input: Sender<Action>) -> glib::JoinHandle<()> {
        let window = window.downgrade();
        glib::spawn_future_local(async move {
            while let Some(url) = self.next().await {
                let Some(window) = window.upgrade() else {
                    break;
                };
                window.unminimize();
                window.present();
                if let Some(url) = url {
                    let _ = input.send(Action::Reminder(url));
                }
            }
        })
    }
}

#[test]
fn seeded_rejected_ticket_does_not_end_activation() {
    let (send, requests) = unbounded();
    let mut receiver = Receiver {
        directory: PathBuf::new(),
        requests,
        app: None,
        signal: None,
    };
    send.unbounded_send(Request::Open("invalid".into(), None))
        .unwrap();
    send.unbounded_send(Request::Present).unwrap();
    drop(send);
    glib::MainContext::new().block_on(async {
        assert_eq!(receiver.next().await, Some(None));
        assert_eq!(receiver.next().await, None);
    });
}

#[test]
fn seeded_dbus_activation_opens_the_note_or_the_start_page() {
    use std::{collections::BTreeMap, fs};
    if !crate::providers::portal_tests::private_session() {
        return;
    }
    let root = glib::user_data_dir();
    let applications = root.join("applications");
    fs::create_dir_all(&applications).unwrap();
    let link = root.join("notes");
    std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &link).unwrap();
    let plan = contract::compile(
        r#"routes nav:
  home "/":
    note "/notes/:id"
component App:
  view:
    column:
      if top(nav).name == "note":
        text top(nav).params.id testId="page"
      else:
        text "Home" testId="page"
"#,
    )
    .unwrap();
    let cases = [
        ("notes", "/notes/42", "42"),
        ("upgrade", "/removed", "Home"),
    ];
    for (name, _, _) in cases {
        fs::write(
            applications.join(format!("org.example.{name}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName=Notes\nExec={}\nDBusActivatable=true\n",
                link.display()
            ),
        )
        .unwrap();
    }
    for (name, path, expected) in cases {
        let mut app = api::describe(&root, &plan, false).unwrap();
        app.id = format!("org.example.{name}");
        let token = glib::uuid_string_random().to_string();
        let tickets = notifications::tickets(&data_dir(&app).unwrap());
        fs::create_dir_all(&tickets).unwrap();
        let ticket = tickets.join(&token);
        fs::write(&ticket, serde_json::to_vec(&("one", path)).unwrap()).unwrap();
        let id = app.id.clone();
        glib::idle_add_local_once(move || {
            let args = (
                "open-reminder",
                vec![token.to_variant()],
                BTreeMap::<String, glib::Variant>::new(),
            );
            let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
            bus.call(
                Some(&id),
                &format!("/org/example/{name}"),
                "org.freedesktop.Application",
                "ActivateAction",
                Some(&args.to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5000,
                gio::Cancellable::NONE,
                |result| {
                    result.unwrap();
                },
            );
        });
        let mut entry = LaunchUrl::default();
        let _receiver = Receiver::register(&app, &plan, &mut entry, true)
            .unwrap()
            .unwrap();
        assert!(!ticket.exists());
        let mut host: crate::Host =
            crate::Host::boot(plan.clone(), entry.url(), (), (), (540, 480)).unwrap();
        host.frame().unwrap();
        assert_eq!(host.text("page").as_deref(), Some(expected));
    }
}
