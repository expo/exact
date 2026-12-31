//! The package worker serializes posts and withdrawals for one session (LLP 1231.000 D29).
use super::*;
use gtk4::{gio, glib, prelude::*};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime};
use std::{fs, path::PathBuf};

const MAX_REMINDERS: usize = 128;
const TICKET_LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub(crate) const DESKTOP: &str = "org.freedesktop.portal.Desktop";
pub(crate) const PATH: &str = "/org/freedesktop/portal/desktop";
pub(crate) const INTERFACE: &str = "org.freedesktop.portal.Notification";

/// What a click on a reminder does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tap {
    Open(String),
    /// The `NotificationEvent` for the root's `notificationclick`.
    Run(Json),
}

struct Reminders {
    prefix: glib::GString,
    bus: Option<gio::DBusConnection>,
    posted: BTreeMap<String, Option<PathBuf>>,
    installed: bool,
    closed: Sender<Result<(), String>>,
}

impl Package {
    /// The window has closed when the runner returns. Give the worker a bounded
    /// chance to withdraw its posts before the executable exits.
    pub fn with_reminders(
        bytes: &[u8],
        run: impl FnOnce(Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let (closed, receive) = channel();
        let package = Self::linked(bytes, move || {
            Box::new(Reminders {
                prefix: glib::uuid_string_random(),
                bus: None,
                posted: BTreeMap::new(),
                installed: false,
                closed,
            })
        })?;
        let result = run(package);
        let cleanup = match receive.recv_timeout(Duration::from_secs(3)) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Disconnected) => Ok(()), // No call opened the worker.
            Err(RecvTimeoutError::Timeout) => Err("Timed out withdrawing Linux reminders".into()),
        };
        result.and(cleanup)
    }
}

fn failure(error: glib::Error) -> String {
    match gio::DBusError::remote_error(&error).as_deref() {
        Some(
            "org.freedesktop.DBus.Error.AccessDenied" | "org.freedesktop.portal.Error.NotAllowed",
        ) => "PermissionDenied: Allow notifications in desktop settings.".into(),
        _ => "Unavailable: Check the session bus and the XDG notification portal.".into(),
    }
}

/// The number that this call puts on the app's icon. Zero clears it.
pub(super) fn badge(operation: &str, args: &Fields) -> Option<u32> {
    match operation {
        "setAppBadge" => args.get("count")?.as_u64()?.try_into().ok(),
        "clearAppBadge" => Some(0),
        _ => None,
    }
}

/// Docks show the number on the app whose desktop file has this id, and drop it when the
/// sender leaves the bus. <https://wiki.ubuntu.com/Unity/LauncherAPI>
fn dock(ctx: &Context, count: u32) -> Result<(), String> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).map_err(failure)?;
    let Some(id) = ctx.data_dir().ok().and_then(Path::file_name) else {
        return Ok(());
    };
    let fields = BTreeMap::from([
        ("count", i64::from(count).to_variant()),
        ("count-visible", (count > 0).to_variant()),
    ]);
    let args = (format!("application://{}.desktop", id.display()), fields).to_variant();
    let interface = "com.canonical.Unity.LauncherEntry";
    let path = "/com/canonical/unity/launcherentry/app";
    bus.emit_signal(None, path, interface, "Update", Some(&args))
        .map_err(failure)
}

/// The desktop file that starts this program.
fn desktop_file(dir: &Path) -> Option<gio::DesktopAppInfo> {
    let id = dir.file_name()?.to_str()?;
    let app = gio::DesktopAppInfo::new(&format!("{id}.desktop"))?;
    let exe = std::env::current_exe().and_then(fs::canonicalize).ok()?;
    (fs::canonicalize(app.executable()).ok()? == exe).then_some(app)
}

pub(crate) fn installed(dir: &Path) -> bool {
    desktop_file(dir).is_some_and(|app| app.boolean("DBusActivatable"))
}

/// Whether this desktop shows the app's reminders. `None` without a portal or a server.
/// The portal keeps a permission only for sandboxed apps, so it has none to read here.
pub fn allowed(ctx: &Context) -> Option<bool> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    // The first call can start the service, which takes longer than a post to a running one.
    let ask = |name, path, interface, method, args: Option<&glib::Variant>| {
        let flags = gio::DBusCallFlags::NONE;
        let stop = gio::Cancellable::NONE;
        bus.call_sync(
            Some(name),
            path,
            interface,
            method,
            args,
            None,
            flags,
            10_000,
            stop,
        )
        .ok()
    };
    let version = (INTERFACE, "version").to_variant();
    let properties = "org.freedesktop.DBus.Properties";
    ask(DESKTOP, PATH, properties, "Get", Some(&version))?;
    let name = "org.freedesktop.Notifications";
    let path = "/org/freedesktop/Notifications";
    let server = ask(name, path, name, "GetServerInformation", None)?;
    let gnome = server.try_child_value(0)?.str() == Some("gnome-shell");
    Some(!gnome || !gnome_silences(ctx))
}

/// GNOME drops the posts of an app that the person switched off in Settings, without an error.
/// It lists an app under its id with single dashes in place of the dots.
/// <https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/main/js/ui/messageTray.js>
fn gnome_silences(ctx: &Context) -> bool {
    let read = || {
        let dir = ctx.data_dir().ok()?;
        desktop_file(dir)?;
        let mut key = dir.file_name()?.to_str()?.replace('.', "-");
        while key.contains("--") {
            key = key.replace("--", "-");
        }
        let list = "org.gnome.desktop.notifications.application";
        let schema = gio::SettingsSchemaSource::default()?.lookup(list, true)?;
        let app = format!("/{}/{}/", list.replace('.', "/"), key);
        let settings = gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, Some(&app));
        schema.has_key("enable").then(|| settings.boolean("enable"))
    };
    read() == Some(false)
}

pub(crate) fn tickets(dir: &Path) -> PathBuf {
    glib::user_runtime_dir()
        .join("exact")
        .join(dir.file_name().unwrap())
        .join("reminders")
}

// A portable window can share the app id with an installed copy. Its live
// actions must not displace destinations kept for desktop activation.
fn ticket_path(folder: &Path, token: &str, installed: bool) -> PathBuf {
    let mut path = folder.join(token);
    if !installed {
        path.set_extension("live");
    }
    path
}

fn expired(posted: SystemTime) -> bool {
    posted.elapsed().is_ok_and(|age| age >= TICKET_LIFETIME)
}

/// Only an installed app limits the count. A portable window with the same app id
/// must not evict destinations the installed copy still shows.
pub(crate) fn prune(folder: &Path, installed: bool) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    let mut kept = std::collections::BTreeSet::new();
    for file in files.flatten() {
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        let token = name.strip_suffix(".live").unwrap_or(name);
        if !glib::uuid_string_is_valid(token) {
            continue;
        }
        let Ok(posted) = file.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        if expired(posted) {
            discard(Some(file.path()));
        } else if installed && token == name {
            kept.insert((posted, file.path()));
            if kept.len() > MAX_REMINDERS {
                discard(kept.pop_first().map(|(_, path)| path));
            }
        }
    }
}

// Only a ticket minted for this application can open a page or run an action. Unlink
// before delivery so two receivers racing on the same token have one winner.
pub(crate) fn consume(dir: &Path, token: &str, expected: Option<&str>) -> Option<Tap> {
    if token.contains('\0') || !glib::uuid_string_is_valid(token) {
        return None;
    }
    let path = ticket_path(&tickets(dir), token, expected.is_none());
    if expired(fs::metadata(&path).ok()?.modified().ok()?) {
        discard(Some(path));
        return None;
    }
    let (id, tap): (String, Json) = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    let tap = match tap {
        Json::String(url) if exact_linux_api::origin::reminder_path(&url) => Tap::Open(url),
        event @ Json::Object(_) => Tap::Run(event),
        _ => return None,
    };
    if expected.is_some_and(|s| s != id) {
        return None;
    }
    fs::remove_file(path).ok()?;
    Some(tap)
}

fn discard(ticket: Option<PathBuf>) {
    if let Some(file) = ticket {
        let _ = fs::remove_file(file);
    }
}

impl Reminders {
    fn connect(&mut self, ctx: &Context) -> Result<gio::DBusConnection, String> {
        if let Some(bus) = &self.bus {
            return Ok(bus.clone());
        }
        let Some(dir) = ctx.data_dir().ok().filter(|dir| installed(dir)) else {
            return gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
                .map_err(failure);
        };
        // Register on a fresh connection, before any toolkit portal call.
        let address =
            gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE)
                .map_err(failure)?;
        let bus = gio::DBusConnection::for_address_sync(
            &address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            gio::Cancellable::NONE,
        )
        .map_err(failure)?;
        let id = dir.file_name().unwrap().to_str().unwrap();
        bus.call_sync(
            Some(DESKTOP),
            PATH,
            "org.freedesktop.host.portal.Registry",
            "Register",
            Some(&(id, BTreeMap::<String, glib::Variant>::new()).to_variant()),
            Some(glib::VariantTy::UNIT),
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
        .map_err(|_| {
            "Unavailable: Install the matching desktop file and a portal with Registry support."
        })?;
        self.installed = true;
        Ok(bus)
    }
}

impl Service for Reminders {
    fn invoke(&mut self, ctx: &Context, operation: &str, args: &Fields) -> Result<Json, String> {
        if let Some(count) = badge(operation, args) {
            return dock(ctx, count).map(|()| Json::Null);
        }
        let own = args
            .get("id")
            .and_then(Json::as_str)
            .ok_or("Missing reminder id")?;
        let id = format!("{}.{own}", self.prefix);
        if operation == "cancelLocal" {
            if !self.posted.contains_key(&id) {
                return Ok(Json::Null);
            }
            self.bus
                .as_ref()
                .ok_or("Missing reminder connection")?
                .call_sync(
                    Some(DESKTOP),
                    PATH,
                    INTERFACE,
                    "RemoveNotification",
                    Some(&(id.as_str(),).to_variant()),
                    Some(glib::VariantTy::UNIT),
                    gio::DBusCallFlags::NO_AUTO_START,
                    2000,
                    gio::Cancellable::NONE,
                )
                .map_err(failure)?;
            discard(self.posted.remove(&id).flatten());
            return Ok(Json::Null);
        }
        let title = args
            .get("title")
            .and_then(Json::as_str)
            .ok_or("Missing reminder title")?;
        let body = args.get("body").and_then(Json::as_str);
        if self.posted.len() >= MAX_REMINDERS && !self.posted.contains_key(&id) {
            return Err("Unavailable: Reuse an existing reminder id in this session.".into());
        }
        let mut fields = BTreeMap::from([("title", title.to_variant())]);
        if let Some(text) = body {
            fields.insert("body", text.to_variant());
        }
        let bus = self.connect(ctx)?;
        self.bus = Some(bus.clone());
        if ctx.cancelled() {
            return Err("Cancelled".into());
        }
        let mut ticket = None;
        let tap = match args.get("tapUrl").and_then(Json::as_str) {
            Some(url) => Some(url.into()),
            None => ctx.reminder_event(own, title, body),
        };
        if let Some(tap) = tap {
            let folder = tickets(ctx.data_dir()?);
            let token = glib::uuid_string_random().to_string();
            let file = ticket_path(&folder, &token, self.installed);
            let payload = serde_json::to_vec(&(&id, tap)).map_err(|e| e.to_string())?;
            fs::create_dir_all(folder)
                .and_then(|_| fs::write(&file, payload))
                .map_err(|e| format!("Cannot save the Linux reminder click: {e}"))?;
            ticket = Some(file);
            let action = if self.installed {
                "app.open-reminder"
            } else {
                "open-reminder"
            };
            fields.insert("default-action", action.to_variant());
            fields.insert("default-action-target", token.to_variant());
        }
        let reply = bus.call_sync(
            Some(DESKTOP),
            PATH,
            INTERFACE,
            "AddNotification",
            Some(&(id.as_str(), fields).to_variant()),
            Some(glib::VariantTy::UNIT),
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        );
        // A timeout leaves delivery uncertain. The portal may already have the post.
        if reply.is_ok()
            || reply
                .as_ref()
                .is_err_and(|e| e.matches(gio::IOErrorEnum::TimedOut))
        {
            discard(self.posted.insert(id, ticket).flatten());
        } else {
            discard(ticket);
        }
        reply.map(|_| Json::Null).map_err(failure)
    }
}

impl Drop for Reminders {
    fn drop(&mut self) {
        let result = self.bus.as_ref().map_or(Ok(()), |bus| {
            if self.installed {
                if let Some(ticket) = self.posted.values().flatten().next() {
                    prune(ticket.parent().unwrap(), true);
                }
            }
            let removals = std::mem::take(&mut self.posted)
                .into_iter()
                .filter_map(|(id, ticket)| {
                    if self.installed && ticket.is_some() {
                        return None;
                    }
                    discard(ticket);
                    Some(id)
                })
                .map(|id| {
                    bus.call_future(
                        Some(DESKTOP),
                        PATH,
                        INTERFACE,
                        "RemoveNotification",
                        Some(&(id,).to_variant()),
                        Some(glib::VariantTy::UNIT),
                        gio::DBusCallFlags::NO_AUTO_START,
                        750,
                    )
                });
            glib::MainContext::new()
                .block_on(futures_util::future::join_all(removals))
                .into_iter()
                .try_for_each(|reply| reply.map(|_| ()).map_err(failure))
        });
        let _ = self.closed.send(result);
    }
}
