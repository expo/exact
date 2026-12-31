//! A toast carries only an opaque ticket and the position of the pressed button.
use super::{Post, KEPT};
use crate::modules::Opener;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

#[derive(serde::Serialize, serde::Deserialize)]
struct Ticket {
    tag: String,
    key: String,
    post: Post,
}

#[derive(Default)]
struct State {
    file: Option<PathBuf>,
    received: bool,
    pending: Vec<Post>,
    window: Option<Opener>,
}

/// One per app session. The app holds the exclusive lock on its folder.
#[derive(Clone, Default)]
pub struct Activation(Arc<Inbox>);

#[derive(Default)]
struct Inbox {
    state: Mutex<State>,
    ready: Condvar,
}

impl Activation {
    pub fn start(&self, data: &Path) {
        self.0.state.lock().unwrap().file = Some(data.join("modules/notifications/clicks.json"));
    }

    /// Wait only on a COM launch, before the window starts.
    pub fn wait(&self, limit: Duration) -> bool {
        let Inbox { state, ready } = &*self.0;
        let state = state.lock().unwrap();
        let (state, _) = ready
            .wait_timeout_while(state, limit, |s| !s.received)
            .unwrap();
        !state.pending.is_empty()
    }

    pub fn connect(&self, window: Opener) -> usize {
        let mut state = self.0.state.lock().unwrap();
        let queued = state.pending.len();
        for click in state.pending.drain(..) {
            click.deliver(&window);
        }
        state.window = Some(window);
        queued
    }

    pub(super) fn change(
        &self,
        tag: &str,
        post: Option<Post>,
        show: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let state = self.0.state.lock().unwrap();
        let file = state.file()?;
        let mut tickets = read(file)?;
        let key = match post {
            Some(post) => {
                let mut bytes = [0; 16];
                getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
                let bytes = u128::from_be_bytes(bytes);
                let key = format!("{bytes:032x}");
                tickets.retain(|t| t.tag != tag);
                tickets.truncate(KEPT - 1);
                tickets.insert(
                    0,
                    Ticket {
                        tag: tag.into(),
                        key: key.clone(),
                        post,
                    },
                );
                key
            }
            None => {
                if !tickets.iter().any(|t| t.tag == tag) {
                    return show("");
                }
                tickets.retain(|t| t.tag != tag);
                String::new()
            }
        };
        // Prepare the replacement before calling Windows. A failed Show keeps the old ticket.
        let next = prepare(file, &tickets)?;
        show(&key)?;
        next.persist(file).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Consume before dispatch. A replay, a replaced post or an unknown button does nothing.
    pub fn press(&self, argument: &str, reply: &str) -> Result<bool, String> {
        let mut state = self.0.state.lock().unwrap();
        // A retired ticket also ends the COM launch. The waiter checks pending under this lock.
        state.received = true;
        self.0.ready.notify_one();
        let (key, button) = match argument.split_once(':') {
            Some((_, "")) => return Ok(false),
            Some(pair) => pair,
            None => (argument, ""),
        };
        let file = state.file()?;
        let mut tickets = read(file)?;
        let Some(index) = tickets.iter().position(|t| t.key == key) else {
            return Ok(false);
        };
        let Some(click) = tickets.remove(index).post.pressed(button, reply) else {
            return Ok(false);
        };
        prepare(file, &tickets)?
            .persist(file)
            .map_err(|e| e.to_string())?;
        if let Some(window) = &state.window {
            click.deliver(window);
        } else {
            state.pending.push(click);
        }
        Ok(true)
    }
}

impl State {
    fn file(&self) -> Result<&Path, String> {
        self.file
            .as_deref()
            .ok_or_else(|| "Missing reminder folder".into())
    }
}

fn read(path: &Path) -> Result<Vec<Ticket>, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn prepare(path: &Path, tickets: &[Ticket]) -> Result<tempfile::NamedTempFile, String> {
    let folder = path.parent().unwrap();
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut next = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut next, tickets).map_err(|e| e.to_string())?;
    Ok(next)
}

#[test]
fn failed_changes_leave_the_original_post_and_two_receivers_have_one_winner() {
    let dir = tempfile::tempdir().unwrap();
    let active = Activation::default();
    active.start(dir.path());
    let post = || Post {
        path: Some("/notes/42".into()),
        event: None,
        actions: Vec::new(),
    };
    let mut ticket = String::new();
    active
        .change("review", Some(post()), |key| {
            ticket = key.into();
            Ok(())
        })
        .unwrap();
    for change in [Some(post()), None] {
        assert!(active
            .change("review", change, |_| Err("Unavailable".into()))
            .is_err());
    }
    assert!(!active.press(&format!("{ticket}:"), "").unwrap());
    let press = || active.press(&ticket, "").unwrap();
    std::thread::scope(|scope| {
        let other = scope.spawn(press);
        assert_ne!(press(), other.join().unwrap());
    });
    assert!(!press());
}

#[test]
fn a_retired_ticket_finishes_the_launch_without_opening_a_window() {
    let dir = tempfile::tempdir().unwrap();
    let active = Activation::default();
    active.start(dir.path());
    assert!(!active.press("retired", "").unwrap());
    let (send, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(active.wait(Duration::from_secs(15)));
    });
    assert_eq!(done.recv_timeout(Duration::from_secs(3)), Ok(false));
}
