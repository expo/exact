//! An installed app exports the action. An uninstalled build receives the portal signal.
use super::*;
pub(super) use crate::providers::notifications::Tap;
use crate::providers::notifications::{self, DESKTOP, INTERFACE, PATH};
use exact_engine_api::Verdict;
use exact_module_schema::local::{NOTIFICATIONS, NOTIFICATION_CLICK};
use exact_plan::{TypesId, Value};
use gtk4::gio;
use std::path::PathBuf;

/// How long an action waits for the focus.
const FOCUS: std::time::Duration = std::time::Duration::from_secs(1);

pub(super) fn open(engine: &mut impl exact_engine_api::Engine, url: &str) {
    if let Err(refusal) = engine.open(url) {
        eprintln!("Could not open the reminder. {}", refusal.fix);
    }
}

/// Run the root's `notificationclick` as an action of the person.
pub(super) fn run(
    event: &serde_json::Value,
    activate: impl FnOnce(&str, &str, &dyn Fn(&exact_plan::Plan, TypesId) -> Option<Value>) -> Verdict,
) {
    let decode = |plan: &exact_plan::Plan, ty| {
        let shape = exact_js_value::Shape::from_plan(plan, ty).ok()?;
        exact_js_value::from_json(event, &shape).ok()
    };
    let verdict = activate(NOTIFICATIONS, NOTIFICATION_CLICK, &decode);
    if verdict != Verdict::Accepted {
        eprintln!("Could not run notificationclick: {verdict:?}");
    }
}

/// Wait until `window` has the focus, which its clipboard writes need. The desktop can also
/// refuse it.
async fn focused(window: &Window) {
    let (tell, mut told) = unbounded();
    let handler = window.connect_is_active_notify(move |_| drop(tell.unbounded_send(())));
    let active = async { while !window.is_active() && told.next().await.is_some() {} };
    select(Box::pin(active), glib::timeout_future(FOCUS)).await;
    window.disconnect(handler);
}

mod installed {
    use super::*;
    use gio::{prelude::*, subclass::prelude::*};

    #[derive(Default)]
    pub struct State(std::cell::RefCell<Option<String>>);

    #[glib::object_subclass]
    impl ObjectSubclass for State {
        const NAME: &'static str = "ExactInstalledApp";
        type Type = Installed;
        type ParentType = gio::Application;
    }

    impl ObjectImpl for State {}

    impl ApplicationImpl for State {
        fn before_emit(&self, platform: &glib::Variant) {
            let platform = glib::VariantDict::new(Some(platform));
            self.0
                .replace(platform.lookup("activation-token").ok().flatten());
        }

        // This also runs while the object is freed, when the default would panic.
        fn dbus_unregister(&self, _: &gio::DBusConnection, _: &str) {}
    }

    glib::wrapper! {
        /// The app's name on the session bus.
        pub struct Installed(ObjectSubclass<State>) @extends gio::Application,
            @implements gio::ActionGroup, gio::ActionMap;
    }

    impl Installed {
        pub fn new(id: &str) -> Self {
            glib::Object::builder()
                .property("application-id", id)
                .build()
        }

        /// The activation token of the last click or launch.
        pub fn token(&self) -> Option<String> {
            self.imp().0.take()
        }
    }
}

enum Request {
    Present,
    Open(String, Option<String>),
}

pub(super) struct Receiver {
    directory: PathBuf,
    requests: futures_channel::mpsc::UnboundedReceiver<Request>,
    app: Option<installed::Installed>,
    signal: Option<gio::SignalSubscription>,
    /// The click that started the app, until its root can hear it.
    first: Option<Tap>,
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
            first: None,
        };
        if notifications::installed(&receiver.directory) {
            let application = installed::Installed::new(&app.id);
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
                Some(Some(Tap::Open(url))) => {
                    let destination = LaunchUrl::reminder(&url);
                    if destination.check(plan).is_ok() {
                        entry.turn(destination);
                    } else {
                        eprintln!("The reminder page is unavailable. Opening the start page.");
                    }
                }
                Some(tap) => receiver.first = tap,
                None => return Ok(None),
            }
        }
        // An activating ticket can be older than the ones this keeps.
        drop(receiver.sweep());
        Ok(Some(receiver))
    }

    fn sweep(&self) -> gio::JoinHandle<()> {
        let folder = notifications::tickets(&self.directory);
        let installed = self.app.is_some();
        gio::spawn_blocking(move || notifications::prune(&folder, installed))
    }

    fn token(&self) -> Option<String> {
        self.app.as_ref()?.token()
    }

    async fn next(&mut self) -> Option<Option<Tap>> {
        if self.first.is_some() {
            return Some(self.first.take());
        }
        loop {
            let Request::Open(token, id) = self.requests.next().await? else {
                return Some(None);
            };
            let directory = self.directory.clone();
            if let Some(tap) = gio::spawn_blocking(move || {
                notifications::consume(&directory, &token, id.as_deref())
            })
            .await
            .ok()?
            {
                return Some(Some(tap));
            }
            eprintln!("The reminder was used, replaced or has expired. Nothing ran.");
        }
    }

    pub fn listen(mut self, window: &Window, input: Sender<Action>) -> glib::JoinHandle<()> {
        let window = window.downgrade();
        glib::spawn_future_local(async move {
            while let Some(tap) = self.next().await {
                let Some(window) = window.upgrade() else {
                    break;
                };
                // The desktop gives the focus for the token of the person's click.
                if let Some(token) = self.token() {
                    window.set_startup_id(&token);
                }
                window.unminimize();
                window.present();
                if let Some(Tap::Run(_)) = tap {
                    focused(&window).await;
                }
                if let Some(tap) = tap {
                    let _ = input.send(Action::Reminder(tap));
                }
            }
        })
    }
}

#[cfg(test)]
#[path = "reminders_tests.rs"]
mod tests;
