//! A host that another process opened (LLP 1172.025 A2a). The person uses that app, so the
//! session reads it, acts in it only while they allow that, and never replaces its world.
use super::{Held, Running};
use crate::api::{Attach, Code, Op, Refused};
use exact_session_host::{Launched, Record};

pub(super) struct Attached {
    owner: u32,
    input: bool,
}

/// What a client asks of a host, by the verb it uses.
enum Asked {
    Read,
    Input(&'static str),
    Other(&'static str),
}

fn record(record: &Record) -> Asked {
    match record {
        Record::Texts(_)
        | Record::Url
        | Record::Requests
        | Record::Cancelled
        | Record::Inspect(_)
        | Record::StyleTrace { .. }
        | Record::State(_)
        | Record::Mounted(_)
        | Record::MountedAt { .. }
        | Record::Revisions
        | Record::Close => Asked::Read,
        Record::Press(_)
        | Record::Action { .. }
        | Record::Type { .. }
        | Record::Back
        | Record::Scroll { .. } => Asked::Input(record.verb().expect("an input has a verb")),
        // Only a drag asks for the live requests.
        Record::LiveRequests | Record::Drag { .. } | Record::FinishDrag => {
            Asked::Other("scroll --drag-ms")
        }
        other => Asked::Other(other.verb().unwrap_or("reopen")),
    }
}

fn asked(op: &Op) -> Asked {
    match op {
        // An unreadable record is refused where it is read.
        Op::Host { record: sent, .. } => {
            serde_json::from_value(sent.clone()).map_or(Asked::Read, |sent| record(&sent))
        }
        Op::Wait { .. } | Op::Attach(_) => Asked::Read,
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
            Asked::Input(_) if attached.input => return None,
            Asked::Input(verb) => format!(
                "`{verb}` needs permission, because a person uses the app that `exact dev {name}` opened. They press a in that terminal, or start it with --agent-input."
            ),
            Asked::Other(verb) => format!(
                "`{verb}` does not run here, because a person owns the app that `exact dev {name}` opened. For a copy of your own, run `exact close {name}`, then `exact open {name} /`."
            ),
        };
        Some(Refused::new(Code::Busy, why))
    }

    /// Hold the app under its host's name. A name in use stays with whoever opened it first.
    pub fn attach(&mut self, app: Attach) -> Result<(), Refused> {
        let name = app.host.as_str();
        if let Some(held) = self.held.get(name) {
            let holder = match &held.attached {
                Some(attached) if attached.owner == app.owner => None,
                Some(_) => Some("an app that another `exact dev` opened"),
                None => Some("an app that `exact open` opened"),
            };
            if let Some(holder) = holder {
                let why = format!("`{name}` names {holder}. Run `exact close {name}` to free it.");
                return Err(Refused::new(Code::Busy, why));
            }
        }
        let host = self.hosts.connect(name, app.socket.as_deref());
        let host = host.ok_or_else(|| {
            Refused::new(Code::NoHost, format!("the session attaches no `{name}`"))
        })?;
        let held = Held {
            live: Some(name.into()),
            attached: Some(Attached {
                owner: app.owner,
                input: app.input,
            }),
            ..self.hold(name, Launched::Plain(host))
        };
        self.held.insert(name.into(), held);
        self.sent += 1;
        Ok(())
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
