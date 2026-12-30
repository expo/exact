//! Gives the app that `exact dev` opened to the session of its folder, so that commands
//! such as `exact show ios` answer for that app (LLP 1172.025 A2a).
use exact_session::{
    api::{Attach, Code, Op, Refused, NO_LISTENER},
    cli::resident,
    client::Client,
};
use std::path::PathBuf;

pub(super) struct Sharing {
    host: &'static str,
    app: PathBuf,
    /// The session holds the app for as long as this connection lasts.
    session: Option<Client>,
    /// Where the open app listens. `Some(None)` is an app without a listener.
    open: Option<Option<PathBuf>>,
    input: bool,
}

impl Sharing {
    pub fn pair(request: &exact_op::Request) -> Result<(Self, Self), &'static str> {
        let input = request.flag("agent-input");
        if input && (!matches!(request.host, Some("ios" | "macos")) || request.flag("once")) {
            return Err("`--agent-input` lets commands act in the app that `exact dev` opens. Use it with host `ios` or `macos` and without `--once`.");
        }
        let sharing = |host| Self {
            host,
            app: request.cwd.clone(),
            session: None,
            open: None,
            input: input && request.host == Some(host),
        };
        Ok((sharing("ios"), sharing("macos")))
    }

    /// The launch key offers the open app again after `exact close`.
    pub fn opened(&mut self, listener: Option<PathBuf>) {
        let name = self.host;
        self.open = Some(listener);
        match self.attach(self.input) {
            Err(why) => {
                eprintln!("exact dev ({name}): `exact show {name}` does not read this app. {why}")
            }
            Ok(()) if self.open != Some(None) => {
                eprintln!("exact dev ({name}): `exact show {name}` reads this app");
                self.tell_input();
            }
            Ok(()) => eprintln!(
                "exact dev ({name}): `exact show {name}` and `exact press {name}` cannot reach this app. {NO_LISTENER}"
            ),
        }
    }

    pub fn toggle_input(&mut self) -> Result<(), String> {
        match &self.open {
            None => return Err("launch an app first with `i` or `m`".into()),
            Some(None) => return Err(NO_LISTENER.into()),
            Some(Some(_)) => {}
        }
        self.attach(!self.input)?;
        self.input = !self.input;
        self.tell_input();
        Ok(())
    }

    fn tell_input(&self) {
        eprintln!(
            "exact dev ({}): {}",
            self.host,
            if self.input && self.host == "macos" {
                "agent input is on. Commands can press and type with your account and data"
            } else if self.input {
                "agent input is on. Commands can press, type, scroll and go back in this app, with your account and data"
            } else {
                "agent input is off"
            }
        );
    }

    fn attach(&mut self, input: bool) -> Result<(), String> {
        let op = Op::Attach(Attach {
            host: self.host.into(),
            socket: self.open.clone().flatten(),
            owner: std::process::id(),
            input,
        });
        let said = |refused: Refused| refused.message;
        if let Some(session) = &self.session {
            match session.call(op.clone()) {
                // `exact close` ended that session.
                Err(refused) if refused.code == Code::Closed => self.session = None,
                answer => return answer.map(drop).map_err(said),
            }
        }
        let session = resident(&self.app)?;
        session.call(op).map_err(said)?;
        self.session = Some(session);
        Ok(())
    }
}

#[cfg(all(test, unix))]
#[path = "sharing_tests.rs"]
mod tests;
