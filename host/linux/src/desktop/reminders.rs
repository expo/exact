//! An installed app exports the action. An uninstalled build receives the portal signal.
use super::*;
use crate::providers::notifications::{self, DESKTOP, INTERFACE, PATH};
use futures_util::stream::FusedStream;
use gtk4::gio;
use std::path::PathBuf;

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
                    *entry = LaunchUrl::reminder(&url);
                    entry.check(plan)?;
                }
                Some(None) => {}
                None => return Ok(None),
            }
        }
        Ok(Some(receiver))
    }

    async fn next(&mut self) -> Option<Option<String>> {
        match self.requests.next().await? {
            Request::Present => Some(None),
            Request::Open(token, id) => {
                let directory = self.directory.clone();
                gio::spawn_blocking(move || {
                    notifications::consume(&directory, &token, id.as_deref())
                })
                .await
                .ok()?
                .map(Some)
            }
        }
    }

    pub fn listen(mut self, window: &Window, input: Sender<Action>) -> glib::JoinHandle<()> {
        let window = window.downgrade();
        glib::spawn_future_local(async move {
            while !self.requests.is_terminated() {
                let Some(url) = self.next().await else {
                    continue;
                };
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
