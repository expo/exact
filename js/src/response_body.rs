//! A native body read is its own continuation so a waiting socket never blocks the JS thread.
use crate::{HostState, ModuleTurn};
use exact_runner::{response_body::ResponseBody, Outcome, Request};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Bodies {
    pub opening: Option<ResponseBody>,
    live: HashMap<u64, ResponseBody>,
    pulls: HashMap<u64, Pull>,
}
struct Pull {
    id: u64,
    claimed: bool,
}
impl Bodies {
    pub fn close(&mut self, id: u64) {
        if let Some(body) = self.live.remove(&id) {
            body.cancel();
        }
    }
    pub fn take(&mut self, token: u64) -> Option<Box<dyn FnOnce() -> Outcome + Send>> {
        let pull = self.pulls.get_mut(&token)?;
        if std::mem::replace(&mut pull.claimed, true) {
            return None;
        }
        let body = self.live.get(&pull.id).cloned();
        Some(Box::new(move || match body {
            Some(reader) => reader.read(),
            None => Outcome::Failed {
                kind: exact_runner::FailureKind::Aborted,
                message: "response body was cancelled".into(),
            },
        }))
    }
    pub fn landed(&mut self, token: u64) {
        self.pulls.remove(&token);
    }
    pub fn discard(&mut self, token: u64) -> bool {
        if let Some(pull) = self.pulls.remove(&token) {
            self.close(pull.id);
            return true;
        }
        false
    }
}
impl Drop for Bodies {
    fn drop(&mut self) {
        for reader in self.live.values() {
            reader.cancel();
        }
    }
}
pub(crate) fn door(
    state: &mut HostState,
    action: &str,
    arg: &str,
) -> Result<Option<String>, String> {
    if action == "open" {
        let body = state.bodies.opening.take().ok_or("missing response body")?;
        let id = state.next_key;
        state.next_key += 1;
        state.bodies.live.insert(id, body);
        return Ok(Some(id.to_string()));
    }
    let id = arg.parse::<u64>().map_err(|_| "invalid response body")?;
    if action == "close" {
        state.bodies.close(id);
    } else {
        let ticket = action
            .parse::<u64>()
            .map_err(|_| "invalid body read ticket")?;
        if !state.bodies.live.contains_key(&id) {
            return Err("response body is closed".into());
        }
        state
            .bodies
            .pulls
            .insert(ticket, Pull { id, claimed: false });
        state
            .requests
            .push((ticket, Request::continuation::<ModuleTurn>(ticket)));
    }
    Ok(None)
}
