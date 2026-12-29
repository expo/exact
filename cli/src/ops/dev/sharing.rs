//! Gives the app that `exact dev ios` opened to the session of its folder, so that commands
//! such as `exact show ios` answer for that app (LLP 1172.025 A2a).
use exact_session::{
    api::{Attach, Code, Op, Refused},
    cli::resident,
    client::Client,
};
use std::path::PathBuf;

pub(super) struct Sharing {
    app: PathBuf,
    /// The session holds the app for as long as this connection lasts.
    session: Option<Client>,
    /// Where the open app listens. `Some(None)` is an app without a listener.
    open: Option<Option<PathBuf>>,
    input: bool,
}

impl Sharing {
    pub fn new(request: &exact_op::Request) -> Result<Self, &'static str> {
        let input = request.flag("agent-input");
        if input && (request.host != Some("ios") || request.flag("once")) {
            return Err("`--agent-input` lets commands act in the app that `exact dev ios` opens. Use it with host `ios` and without `--once`.");
        }
        Ok(Self {
            app: request.cwd.clone(),
            session: None,
            open: None,
            input,
        })
    }

    /// A launch or the i key offers the open app, even after `exact close ios`.
    pub fn opened(&mut self, listener: Option<PathBuf>) {
        self.open = Some(listener);
        match self.attach(self.input) {
            Err(why) => {
                eprintln!("exact dev (iOS): `exact show ios` does not read this app. {why}")
            }
            Ok(()) if self.open != Some(None) => {
                eprintln!("exact dev (iOS): `exact show ios` reads this app");
                self.tell_input();
            }
            Ok(()) => {}
        }
    }

    pub fn toggle_input(&mut self) -> Result<(), String> {
        match &self.open {
            None => return Err("launch iOS first with `i`".into()),
            Some(None) => return Err("this build of the app has no listener".into()),
            Some(Some(_)) => {}
        }
        self.attach(!self.input)?;
        self.input = !self.input;
        self.tell_input();
        Ok(())
    }

    fn tell_input(&self) {
        eprintln!(
            "exact dev (iOS): {}",
            if self.input {
                "agent input is on. Commands can press, type, scroll and go back in this app, with your account and data"
            } else {
                "agent input is off"
            }
        );
    }

    fn attach(&mut self, input: bool) -> Result<(), String> {
        let op = Op::Attach(Attach {
            host: "ios".into(),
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
