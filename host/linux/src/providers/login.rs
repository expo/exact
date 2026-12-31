//! Opens the app at login through its entry in the folder `autostart`
//! (<https://specifications.freedesktop.org/autostart-spec/latest/>).
use super::*;
use crate::portal::{Options, Portal};
use futures_channel::mpsc::{unbounded, UnboundedSender};
use futures_util::{
    future::{select, Either},
    StreamExt,
};
use gtk4::{
    gio::{self, prelude::*, FileMonitorEvent},
    glib::{self, variant::ToVariant, KeyFile, KeyFileFlags},
};
use serde_json::json;
use std::{ffi::OsString, fs, io::ErrorKind, pin::pin, process::Command, time::Duration};

/// The only argument of a program that the entry started.
const ARGUMENT: &str = "--exact-login";
const GROUP: &str = "Desktop Entry";
const BACKGROUND: &str = "org.freedesktop.portal.Background";

/// Whether a program with these arguments was started by the login.
pub(crate) fn starts(args: &[OsString]) -> bool {
    matches!(args, [arg] if arg == ARGUMENT)
}

impl Package {
    /// The provider of an app that offers to open at login.
    pub fn login_item(bytes: &[u8], id: &str, name: &str) -> Result<Self, String> {
        let entry = Entry {
            file: glib::user_config_dir()
                .join("autostart")
                .join(format!("{id}.desktop")),
            // An update of the running app replaces this file, and its path changes then.
            program: std::env::current_exe().map_err(|e| e.to_string())?,
            name: name.into(),
            at_login: starts(&std::env::args_os().skip(1).collect::<Vec<_>>()),
            sandboxed: Path::new("/.flatpak-info").exists(),
        };
        Self::linked(bytes, move || Box::new(Login::new(entry)))
    }
}

struct Entry {
    file: PathBuf,
    program: PathBuf,
    name: String,
    at_login: bool,
    /// The app sees a folder of its own, and the portal writes the entry of the desktop. The file
    /// then records what the portal answered.
    sandboxed: bool,
}

impl Entry {
    fn error(&self, error: impl std::fmt::Display) -> String {
        format!("Open at login: {}: {error}", self.file.display())
    }

    /// Whether the desktop starts this app at login.
    fn enabled(&self) -> Result<bool, String> {
        let bytes = match fs::read(&self.file) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            bytes => bytes.map_err(|e| self.error(e))?,
        };
        let keys = KeyFile::new();
        let bytes = glib::Bytes::from_owned(bytes);
        // The desktop starts nothing for a file that it cannot read.
        if keys.load_from_bytes(&bytes, KeyFileFlags::NONE).is_err() {
            return Ok(false);
        }
        let switch = |key, unset| keys.boolean(GROUP, key).unwrap_or(unset);
        if switch("Hidden", false) || !switch("X-GNOME-Autostart-enabled", true) {
            return Ok(false);
        }
        let text = |key| keys.string(GROUP, key).ok();
        let command = text("Exec").and_then(|exec| glib::shell_parse_argv(exec).ok());
        let Some(program) = command.and_then(|words| words.into_iter().next()) else {
            return Ok(false);
        };
        let program = program.to_string_lossy().replace("%%", "%");
        let Some(program) = glib::find_program_in_path(program) else {
            return Ok(false);
        };
        if text("TryExec").is_some_and(|name| glib::find_program_in_path(name).is_none()) {
            return Ok(false);
        }
        let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.into());
        if real(&program) != real(&self.program) {
            return Err(
                "Another copy of this app opens at login. Turn off Open at login in that copy first."
                    .into(),
            );
        }
        Ok(true)
    }

    fn write(&self, enable: bool) -> Result<(), String> {
        if !enable {
            return match fs::remove_file(&self.file) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err(self.error(e)),
                _ => Ok(()),
            };
        }
        let program = self.program.to_str();
        let program =
            program.ok_or("Open at login: move this app to a folder with a UTF-8 name")?;
        let keys = KeyFile::new();
        for (key, value) in [
            ("Type", "Application"),
            ("Name", &self.name),
            ("Exec", &format!("{} {ARGUMENT}", quoted(program))),
            // The desktop skips the entry once the app is removed.
            ("TryExec", program),
            ("Terminal", "false"),
        ] {
            keys.set_string(GROUP, key, value);
        }
        let folder = self.file.parent().ok_or("Open at login: no folder")?;
        fs::create_dir_all(folder).map_err(|e| self.error(e))?;
        keys.save_to_file(&self.file).map_err(|e| self.error(e))
    }

    fn set(&self, enable: bool, cancelled: impl Fn() -> bool) -> Result<(), String> {
        self.enabled()?;
        if self.sandboxed {
            let main = glib::MainContext::new();
            let asked = main.with_thread_default(|| {
                main.block_on(async {
                    let ended = async {
                        while !cancelled() {
                            glib::timeout_future(Duration::from_millis(100)).await;
                        }
                    };
                    // Dropping the question closes it for the person.
                    match select(pin!(self.ask(enable)), pin!(ended)).await {
                        Either::Left((asked, _)) => asked,
                        Either::Right(_) => None,
                    }
                })
            });
            if asked.ok().flatten() != Some(enable) {
                return Err("PermissionDenied: Allow this app to run in the background in the desktop's settings.".into());
            }
        }
        self.write(enable)
    }

    /// What the portal set, if it answered.
    async fn ask(&self, enable: bool) -> Option<bool> {
        let command = vec![self.program.to_str()?, ARGUMENT];
        let options = Options::from([
            ("autostart".into(), enable.to_variant()),
            ("commandline".into(), command.to_variant()),
        ]);
        let portal = Portal::connect(BACKGROUND).await?;
        let arguments = |options| ("", options).to_variant();
        let results = portal.ask("RequestBackground", options, arguments).await?;
        results.get("autostart")?.get()
    }

    fn answer(&self) -> Result<Json, String> {
        let enabled = self.enabled()?;
        let status = if enabled { "enabled" } else { "notRegistered" };
        Ok(json!({"enabled": enabled, "status": status, "launchedAtLogin": self.at_login}))
    }
}

/// An argument of `Exec`
/// (<https://specifications.freedesktop.org/desktop-entry-spec/latest/exec-variables.html>).
fn quoted(argument: &str) -> String {
    let mut out = String::from("\"");
    for c in argument.chars() {
        match c {
            '"' | '`' | '$' | '\\' => out.push('\\'),
            '%' => out.push('%'),
            _ => {}
        }
        out.push(c);
    }
    out + "\""
}

enum Heard {
    Changed,
    Closed,
}

struct Login {
    entry: Arc<Entry>,
    readers: Vec<UnboundedSender<Heard>>,
}

impl Login {
    fn new(entry: Entry) -> Self {
        Self {
            entry: Arc::new(entry),
            readers: Vec::new(),
        }
    }
}

impl Service for Login {
    fn invoke(&mut self, context: &Context, name: &str, args: &Fields) -> Result<Json, String> {
        match name {
            "loginItem" => {
                let page = context.sender()?;
                let (send, mut heard) = unbounded();
                let (closed, entry) = (send.clone(), self.entry.clone());
                self.readers.retain(|reader| !reader.is_closed());
                self.readers.push(send.clone());
                let start = move || {
                    let main = glib::MainContext::new();
                    let hook = main.clone();
                    // GLib before 2.86 can free this context while another thread wakes its
                    // future, so the wake runs here and the page only holds the context.
                    page.on_close(move || {
                        hook.invoke(move || drop(closed.unbounded_send(Heard::Closed)));
                    });
                    let _ = main.with_thread_default(|| {
                        main.block_on(follow(page, &entry, send, &mut heard));
                    });
                };
                let thread = thread::Builder::new().name("login item".into());
                let thread = thread.spawn(start);
                thread.map(|_| Json::Null).map_err(|e| e.to_string())
            }
            "setLoginItem" => {
                let enable = args.get("enabled").and_then(Json::as_bool);
                let enable = enable.ok_or("Missing enabled")?;
                self.entry.set(enable, || context.cancelled())?;
                self.readers
                    .retain(|reader| reader.unbounded_send(Heard::Changed).is_ok());
                self.entry.answer()
            }
            _ => {
                let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
                let open = !self.entry.sandboxed && commands(&desktops).any(run);
                open.then_some(Json::Bool(true)).ok_or_else(|| {
                    "Open the list of startup apps in the desktop's settings.".into()
                })
            }
        }
    }
}

/// Send the state to the page whenever it differs from the last.
async fn follow(
    page: Sender<Json>,
    entry: &Entry,
    send: UnboundedSender<Heard>,
    heard: &mut futures_channel::mpsc::UnboundedReceiver<Heard>,
) {
    let file = gio::File::for_path(&entry.file);
    let monitor = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
    if let Ok(monitor) = &monitor {
        monitor.connect_changed(move |_, _, _, event| {
            // A file that is still being written has another event at its end.
            if !matches!(event, FileMonitorEvent::Created | FileMonitorEvent::Changed) {
                let _ = send.unbounded_send(Heard::Changed);
            }
        });
    }
    let mut shown = None;
    loop {
        match entry.answer() {
            Ok(value) if shown.as_ref() == Some(&value) => {}
            Ok(value) => {
                shown = Some(value.clone());
                if page.send(value).is_err() {
                    return;
                }
            }
            Err(e) => return page.fail(&e),
        }
        if !matches!(heard.next().await, Some(Heard::Changed)) {
            return;
        }
    }
}

/// The programs of these desktops that list the startup apps, the preferred one first.
fn commands(desktops: &str) -> impl Iterator<Item = &'static [&'static str]> + '_ {
    let of = |desktop| -> &[&[&str]] {
        match desktop {
            "KDE" => &[
                &["systemsettings", "kcm_autostart"],
                &["systemsettings5", "kcm_autostart"],
            ],
            "GNOME" | "Unity" => &[&["gnome-session-properties"], &["gnome-tweaks"]],
            "X-Cinnamon" => &[&["cinnamon-settings", "startup"]],
            "MATE" => &[&["mate-session-properties"]],
            "XFCE" => &[&["xfce4-session-settings"]],
            _ => &[],
        }
    };
    desktops.split(':').flat_map(of).copied()
}

fn run(command: &[&str]) -> bool {
    let Ok(mut child) = Command::new(command[0]).args(&command[1..]).spawn() else {
        return false;
    };
    // Something has to read its exit status.
    let _ = thread::Builder::new().spawn(move || child.wait());
    true
}

#[cfg(test)]
#[path = "login/tests.rs"]
mod tests;
