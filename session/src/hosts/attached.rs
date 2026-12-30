//! A host that another process opened (LLP 1172.025 A2a). The person uses that app, so the
//! session reads it, acts in it only while they allow that, and never replaces its world.
use super::{Held, Running};
use crate::api::{Attach, Code, Op, Refused};
use exact_session_host::{Launched, Record};

/// What a client asks of a host, by the verb it uses.
enum Asked<'a> {
    Read,
    Input(&'a str),
    Other(&'a str),
}

fn action(verb: &str) -> Asked<'_> {
    match verb {
        "press" | "type" | "back" | "scroll" => Asked::Input(verb),
        _ => Asked::Other(verb),
    }
}

fn record(record: &Record) -> Asked<'static> {
    match record {
        Record::Texts(_)
        | Record::Url
        | Record::Requests
        | Record::Cancelled
        | Record::Inspect(_)
        | Record::Style { .. }
        | Record::StyleTrace { .. }
        | Record::State(_)
        | Record::Mounted(_)
        | Record::MountedAt { .. }
        | Record::Revisions
        | Record::Close => Asked::Read,
        // Only a drag asks for the live requests.
        Record::LiveRequests | Record::Drag { .. } | Record::FinishDrag => {
            Asked::Other("scroll --drag-ms")
        }
        other => action(other.verb().unwrap_or("reopen")),
    }
}

fn asked(op: &Op) -> Asked<'_> {
    match op {
        // An unreadable record is refused where it is read.
        Op::Host { record: sent, .. } => {
            serde_json::from_value(sent.clone()).map_or(Asked::Read, |sent| record(&sent))
        }
        Op::Wait { .. } | Op::Attach(_) => Asked::Read,
        Op::RequestsBefore { verb, .. } => action(verb),
        Op::StartOpen { .. } | Op::StartLiveOpen { .. } => Asked::Other("open"),
        Op::ReopenHost { .. } => Asked::Other("reopen"),
        Op::UndoHost { .. } => Asked::Other("undo"),
        Op::EditHostToken { .. } => Asked::Other("set-token"),
        Op::EditStyle { .. } => Asked::Other("set-style"),
        Op::Selection { .. } => Asked::Other("select"),
        _ => Asked::Other("why"),
    }
}

impl Running {
    /// Why the person's app does not take `op`, if `op` names one.
    pub fn withheld(&self, op: &Op) -> Option<Refused> {
        let name = crate::handles::Handles::target(op)?;
        let attached = self.held.get(name)?.attached.as_ref()?;
        let why = match asked(op) {
            Asked::Read => return None,
            // Without a socket, permission would not help. The host says why.
            Asked::Input(_) if attached.input || attached.socket.is_none() => return None,
            Asked::Input(verb) => format!(
                "`{verb}` needs permission, because a person uses the app that `exact dev {name}` opened. They press a in that terminal, or start it with --agent-input."
            ),
            Asked::Other(verb) if name == "macos" => format!(
                "`{verb}` cannot run in the shared Mac app. Use `exact close macos` to stop sharing and leave the app open."
            ),
            Asked::Other(verb) => {
                // Frames are recorded in device time.
                let live = if verb == "record" { " --live" } else { "" };
                format!(
                    "`{verb}` does not run here, because a person owns the app that `exact dev {name}` opened. For a copy of your own, run `exact close {name}`, then `exact open {name} /{live}`."
                )
            }
        };
        Some(Refused::new(Code::Busy, why))
    }

    /// Hold the app under its host's name. A name in use stays with whoever opened it first.
    pub fn attach(&mut self, app: Attach) -> Result<(), Refused> {
        let name = app.host.clone();
        if let Some(held) = self.held.get_mut(&name) {
            let holder = match &mut held.attached {
                Some(attached) if attached.owner == app.owner => {
                    // Changing permission on the same app keeps its revisions and tickets.
                    if attached.socket == app.socket {
                        attached.input = app.input;
                        return Ok(());
                    }
                    None
                }
                Some(_) => Some("an app that another `exact dev` opened"),
                None => Some("an app that `exact open` opened"),
            };
            if let Some(holder) = holder {
                let why = format!("`{name}` names {holder}. Run `exact close {name}` to free it.");
                return Err(Refused::new(Code::Busy, why));
            }
        }
        let host = self.hosts.connect(&name, app.socket.as_deref());
        let host = host.ok_or_else(|| {
            Refused::new(Code::NoHost, format!("the session attaches no `{name}`"))
        })?;
        let held = Held {
            live: Some(name.clone()),
            attached: Some(Box::new(app)),
            ..self.hold(&name, Launched::Plain(host))
        };
        self.held.insert(name, held);
        self.sent += 1;
        Ok(())
    }

    pub fn needs_host(&self, op: &Op) -> bool {
        matches!(
            op,
            Op::Show(_)
                | Op::PublishedSite(_)
                | Op::Outstanding
                | Op::Selection { host: None, .. }
                | Op::Sync(exact_engine_api::Question::Find { .. })
        ) && ["ios", "macos"]
            .iter()
            .all(|name| self.held.get(*name).is_some_and(|h| h.attached.is_some()))
    }

    /// The process that opened these apps has gone.
    pub fn release(&mut self, owner: u32) {
        self.held
            .retain(|_, held| held.attached.as_ref().is_none_or(|a| a.owner != owner));
        self.sent += 1;
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}
