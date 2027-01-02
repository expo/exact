//! Bind one installed login route to the primary application (LLP 1231.000 D24).
use super::*;
use gtk4::gio::{self, AppInfo, AppLaunchContext, Application, ApplicationFlags};
use std::sync::Mutex;
use url::Url;

struct Pending {
    state: String,
    send: Sender<Result<String, AuthError>>,
}

#[derive(Clone)]
pub(super) struct Browser {
    pub(super) route: Route,
    pub(super) window: Rc<glib::WeakRef<Window>>,
}

impl Browser {
    /// What asks the person to sign in, with dialogs that `notices` opens.
    pub(super) fn authorize(&self, name: &str, notices: UnboundedSender<Notice>) -> Authorize {
        let (route, title) = (self.route.clone(), name.to_owned());
        Arc::new(move |step, cancel| match step {
            SignInStep::Authorize { url } => {
                route.authorize(url, &notices, cancel).map(Proof::Callback)
            }
            _ => route.ask(&title, &notices, cancel),
        })
    }
}

#[derive(Clone)]
pub(super) struct Route {
    id: String,
    auth: api::account::AuthConfig,
    read: product::Read,
    pending: Arc<Mutex<Option<Pending>>>,
}

fn state(uri: &str) -> Option<String> {
    let url = Url::parse(uri).ok()?;
    let mut values = url.query_pairs().filter(|(key, _)| key == "state");
    let value = values.next()?.1.into_owned();
    (!value.is_empty() && values.next().is_none()).then_some(value)
}

pub(super) enum Notice {
    Waiting(gio::Cancellable, Sender<Result<String, AuthError>>),
    Password {
        name: String,
        service: String,
        cancel: gio::Cancellable,
        reply: password::Reply,
    },
    Problem(String),
}

/// Open the dialogs of a sign-in over `window`. `front` is the window that comes forward with the
/// answer of the browser.
pub(super) fn listen(
    window: Rc<glib::WeakRef<Window>>,
    front: Rc<glib::WeakRef<Window>>,
    mut notices: futures_channel::mpsc::UnboundedReceiver<Notice>,
) -> glib::JoinHandle<()> {
    glib::MainContext::default().spawn_local(async move {
        while let Some(notice) = notices.next().await {
            let Some(window) = window.upgrade() else {
                break;
            };
            front.set(Some(&window));
            match notice {
                Notice::Problem(reason) => gtk4::AlertDialog::builder()
                    .message("Sign-in unavailable")
                    .modal(false)
                    .detail(reason)
                    .buttons(["Close"])
                    .build()
                    .show(Some(&window)),
                Notice::Password {
                    name,
                    service,
                    cancel,
                    reply,
                } => {
                    if !cancel.is_cancelled() {
                        password::show(&window, &name, &service, cancel, reply);
                    }
                }
                Notice::Waiting(cancel, send) => {
                    if cancel.is_cancelled() {
                        continue;
                    }
                    gtk4::AlertDialog::builder()
                        .message("Complete sign-in in your browser")
                        .modal(false)
                        .buttons(["Cancel"])
                        .cancel_button(0)
                        .build()
                        .choose(Some(&window), Some(&cancel), move |selected| {
                            if selected.is_ok() {
                                let _ = send.send(Err(AuthError::AuthorizationRefused));
                            }
                        });
                }
            }
        }
    })
}

impl Route {
    pub(super) fn new(id: &str, auth: api::account::AuthConfig, read: product::Read) -> Self {
        Self {
            id: id.to_owned(),
            auth,
            read,
            pending: Default::default(),
        }
    }

    fn installed(&self) -> Result<(), String> {
        product::verify_install(&self.id, &self.auth, self.read)?;
        let remedy = || {
            format!(
                "Set {}.desktop as the handler for {} links in your desktop settings.",
                self.id, self.id
            )
        };
        let entry = AppInfo::default_for_uri_scheme(&self.id)
            .and_then(|info| info.downcast::<gio::DesktopAppInfo>().ok())
            .ok_or_else(remedy)?;
        let args = entry
            .commandline()
            .and_then(|cmd| glib::shell_parse_argv(cmd).ok())
            .ok_or_else(remedy)?;
        let expected = [product::installed(&self.id).into_os_string(), "%u".into()];
        if entry.boolean("DBusActivatable")
            || entry.id().as_deref() != Some(&format!("{}.desktop", self.id))
            || args != expected
        {
            return Err(remedy());
        }
        Ok(())
    }

    /// Ask for the user name and password until the person answers or `cancel` ends it.
    pub(super) fn ask(
        &self,
        name: &str,
        notices: &UnboundedSender<Notice>,
        cancel: &gio::Cancellable,
    ) -> Result<Proof, AuthError> {
        let (reply, receive) = mpsc::channel();
        let _ = notices.unbounded_send(Notice::Password {
            name: name.into(),
            service: self.auth.issuer.clone(),
            cancel: cancel.clone(),
            reply,
        });
        receive.recv().unwrap_or(Err(AuthError::AccessDenied))
    }

    /// Sign in at `url` in the browser. `cancel` ends it, and a reply that comes later is refused.
    fn authorize(
        &self,
        url: &str,
        notices: &UnboundedSender<Notice>,
        cancel: &gio::Cancellable,
    ) -> Result<String, AuthError> {
        let problem = |reason| {
            let _ = notices.unbounded_send(Notice::Problem(reason));
            AuthError::AuthorizationRefused
        };
        self.installed().map_err(problem)?;
        let result = self.wait(url, notices, cancel, || {
            AppInfo::launch_default_for_uri(url, AppLaunchContext::NONE)
        });
        if result.is_ok() {
            self.installed().map_err(problem)?;
        }
        result
    }

    /// Wait for the reply to `url`, which `open` shows in the browser.
    pub(super) fn wait(
        &self,
        url: &str,
        notices: &UnboundedSender<Notice>,
        cancel: &gio::Cancellable,
        open: impl FnOnce() -> Result<(), glib::Error>,
    ) -> Result<String, AuthError> {
        let problem = |reason: &str| {
            let _ = notices.unbounded_send(Notice::Problem(reason.into()));
            AuthError::AuthorizationRefused
        };
        let state = state(url).ok_or(AuthError::InvalidCallback)?;
        let (send, receive) = mpsc::channel();
        {
            let mut pending = self.pending.lock().unwrap();
            // An attempt that has ended must not replace the one of another window.
            if cancel.is_cancelled() {
                return Err(AuthError::AccessDenied);
            }
            *pending = Some(Pending {
                state: state.clone(),
                send: send.clone(),
            });
        }
        let (pending, own, ended) = (self.pending.clone(), state.clone(), send.clone());
        // This runs at once if the window has closed meanwhile.
        let watch = cancel.connect_cancelled(move |_| {
            pending.lock().unwrap().take_if(|p| p.state == own);
            let _ = ended.send(Err(AuthError::AccessDenied));
        });
        if cancel.is_cancelled() {
            return Err(AuthError::AccessDenied);
        }
        let _ = notices.unbounded_send(Notice::Waiting(cancel.clone(), send));
        let result = open()
            .map_err(|_| problem("Choose a default web browser and try again."))
            .and_then(|_| {
                receive
                    .recv_timeout(Duration::from_secs(180))
                    .map_err(|_| problem("Sign-in timed out. Try again."))?
            });
        self.pending.lock().unwrap().take_if(|p| p.state == state);
        if let Some(watch) = watch {
            cancel.disconnect_cancelled(watch);
        }
        // Close the dialog.
        cancel.cancel();
        result
    }

    pub(super) fn deliver(&self, uri: &str) -> bool {
        let Some((route, _)) = uri.split_once('?') else {
            return false;
        };
        if route != self.auth.callback_uri || uri.contains('#') {
            return false;
        }
        // Route before consuming the slot. The door validates the complete reply.
        let Some(state) = state(uri) else {
            return false;
        };
        self.pending
            .lock()
            .unwrap()
            .take_if(|p| p.state == state)
            .is_some_and(|pending| pending.send.send(Ok(uri.to_owned())).is_ok())
    }
}

/// A callback launch only forwards the URI. Open app data on primary activation.
pub(super) fn launch(
    id: &str,
    auth: api::account::AuthConfig,
    callback: Option<&str>,
    read: product::Read,
    start: impl FnOnce(Browser) -> Result<(), String>,
) -> Result<(), String> {
    let bus_id = format!("org.exact3.Login.{id}");
    if !Application::id_is_valid(&bus_id) {
        return Err("Invalid Linux account application identity".into());
    }
    let mut argv = vec![id];
    if let Some(uri) = callback {
        if !uri.starts_with(&format!("{id}:/")) {
            return Err("Unexpected application argument".into());
        }
        argv.push(uri);
    }
    let app = Application::new(Some(&bus_id), ApplicationFlags::HANDLES_OPEN);
    let browser = Browser {
        route: Route::new(id, auth, read),
        window: Rc::default(),
    };
    let primary = browser.clone();
    app.connect_open(move |_, files, _| {
        if matches!(files, [file] if primary.route.deliver(&file.uri())) {
            if let Some(window) = primary.window.upgrade() {
                window.present();
            }
        }
    });
    let front = browser.window.clone();
    app.connect_activate(move |_| {
        if let Some(window) = front.upgrade() {
            window.present();
        }
    });
    app.register(gio::Cancellable::NONE)
        .map_err(|_| "Cannot register the desktop sign-in receiver")?;
    if callback.is_none() {
        if app.is_remote() {
            return Err(format!(
                "Close the running copy of {id} before starting another build."
            ));
        }
        if app.dbus_connection().is_none() {
            return Err("A desktop session bus is required".into());
        }
        // The registered application hears the bus from the main loop that the windows run.
        return start(browser);
    }
    if app.run_with_args(&argv) != glib::ExitCode::SUCCESS {
        return Err("Cannot start the desktop application".into());
    }
    Ok(())
}
