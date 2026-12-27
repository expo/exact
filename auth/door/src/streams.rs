//! The credentials of a stream that the shown engine reads (LLP 1016.000 D11, LLP 1172.009 E5).
//! The host owns the connection, which outlives any one answer, so it has no capability.
use crate::work::Unfilled;
use crate::{AccountDoor, Unheld};
use exact_secrets::LeasedBackend;
use exact_store_api::StoreDirectory;

/// Why a stream was not opened. Nothing was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unopened {
    /// Another holder has the store's lease. Ask again at [`AccountDoor::deadline`].
    Busy,
    /// The engine that asked is retired.
    Retired,
    /// What the engine hears, with no credential in it.
    Refused(String),
}

impl<B: LeasedBackend + 'static, D: StoreDirectory + 'static> AccountDoor<'_, B, D> {
    /// Open a stream at `url` through `open`, its credentials filled now, for the engine shown at
    /// `generation`. The login is checked as in [`AccountDoor::dispatch`], and `open` likewise only
    /// hands the request off. An expired credential is refused: a stream asks for no refresh.
    pub fn open_stream<R>(
        &mut self,
        generation: u64,
        url: &str,
        headers: Vec<(String, String)>,
        open: impl FnOnce(Vec<(String, String)>) -> R,
    ) -> Result<R, Unopened> {
        self.follow();
        if self.contended {
            return Err(Unopened::Busy);
        }
        let engine = self.engine_ref();
        let engine = engine.filter(|_| self.generation() == generation);
        let Some(engine) = engine.filter(|_| self.verified == self.opened) else {
            return Err(Unopened::Retired);
        };
        let seal = engine.account_seal().unwrap_or_default();
        let headers = match self.fill(headers, seal, url) {
            Ok(headers) => headers,
            Err(Unfilled::Busy) => {
                self.contended = true;
                return Err(Unopened::Busy);
            }
            Err(Unfilled::Expired(why) | Unfilled::Refused(why)) => {
                return Err(Unopened::Refused(why))
            }
        };
        let (mut open, mut opened) = (Some((open, headers)), None);
        let held = self.committed.holding(self.opened, false, &mut || {
            opened = open.take().map(|(open, headers)| open(headers));
        });
        match (held, opened) {
            (Ok(()), Some(opened)) => Ok(opened),
            (Err(Unheld::Busy), _) => {
                self.contended = true;
                Err(Unopened::Busy)
            }
            _ => Err(Unopened::Retired),
        }
    }
}
