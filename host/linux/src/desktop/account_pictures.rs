//! The pictures in the window of an account (LLP 1162.003 D3).
use super::*;
use crate::reads::pictures::{Ask, Wanted};
use exact_auth_door::DoorWork;
#[cfg(feature = "picture-cache")]
use exact_auth_oauth::AccountState;
use exact_core_engine::{HttpOwner, Picture};

pub(super) type Open = Box<dyn FnOnce() -> Result<reads::Reads, String> + Send>;

/// The answer goes through the door, which drops it for a login that has ended and refreshes
/// the token once after a 401.
struct Asked {
    work: DoorWork,
    send: Option<Sender<Answer>>,
    input: Sender<Action>,
}

impl Asked {
    fn deliver(&mut self, reply: Reply) {
        let answer = Answer::Picture(self.work.capability().clone(), reply);
        if self
            .send
            .take()
            .is_some_and(|send| send.send(answer).is_ok())
        {
            let _ = self.input.send(Action::Wake);
        }
    }
}

impl Wanted for Asked {
    fn picture(&self) -> Option<&Picture> {
        self.work.picture()
    }
    fn give(mut self: Box<Self>, reply: Reply) {
        self.deliver(reply);
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        if self.send.is_some() {
            self.deliver(reads::refused("no worker fetched the picture"));
        }
    }
}

impl<B: LeasedBackend + 'static> Session<'_, B> {
    /// Fetch the picture that `work` asks for. False means the door has more to hand out.
    pub(super) fn show(&mut self, work: DoorWork) -> bool {
        let engine = self.door.engine_ref().map(|engine| engine.engine());
        let owner = engine.and_then(|engine| engine.http_owner(work.engine_capability()?));
        let source = match owner {
            Some(HttpOwner::Resource(name)) => name.to_owned(),
            _ => String::new(),
        };
        let asked = Box::new(Asked {
            work: work.clone(),
            send: Some(self.send.clone()),
            input: self.input.clone(),
        });
        let Some(reads) = &self.pictures else {
            asked.give(reads::refused("this window shows no pictures"));
            return true;
        };
        // A parameter can have made another address than the declared one.
        if work.method() != "GET" || !work.body().is_empty() || !api::read_url(work.url()) {
            asked.give(reads::refused(
                "a picture needs a GET to its declared address",
            ));
            return true;
        }
        let ask = |headers| Ask {
            url: work.url(),
            headers,
            source: &source,
            forced: work.forced(),
        };
        let mut asked = Some(asked);
        let sent = self.door.dispatch(&work, |out| {
            let pictures = reads.pictures().expect("reads have pictures");
            pictures.ask(ask(out.headers.to_vec()), asked.take().unwrap());
        });
        if let Some(mut unsent) = asked {
            // The door keeps the request, or has answered it.
            unsent.send = None;
        }
        !matches!(sent, Err(verdict) if verdict != exact_engine_api::Verdict::Delayed)
    }

    /// Keep pictures for the account that is signed in, and none once nobody is.
    pub(super) fn follow_account(&self) -> Result<(), String> {
        #[cfg(feature = "picture-cache")]
        if let Some(cache) = self
            .pictures
            .as_ref()
            .and_then(|r| r.pictures()?.cache.as_ref())
        {
            let account = self.door.snapshot();
            match account.state {
                AccountState::SignedIn => cache.observe(&account.subject)?,
                AccountState::SignedOut => cache.observe("")?,
                // The keyring can open again for the same account.
                AccountState::Locked | AccountState::Unavailable => {}
            }
        }
        Ok(())
    }
}
