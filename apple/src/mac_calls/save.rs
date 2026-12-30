//! Observe the one write released by a settled workspace's Save press.
use exact_engine_api::{Call, Reply};

pub(super) enum Save {
    Armed(String),
    Pending(u64),
    Finished(bool),
}

impl Save {
    pub(super) fn issue<T>(&mut self, call: &Call<T>, ticket: u64) {
        if let Self::Armed(names) = self {
            if names.split_once('\0') == Some((&call.target, &call.source)) {
                *self = Self::Pending(ticket);
            }
        }
    }

    pub(super) fn answer(&mut self, ticket: u64, reply: &Reply) {
        if matches!(self, Self::Pending(id) if *id == ticket) {
            *self = Self::Finished(matches!(reply, Reply::Called(Ok(_))));
        }
    }
}
