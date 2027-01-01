//! What becomes of a write that must outlive the interruption (LLP 1283.000 D4).
#![no_std]
extern crate alloc;

mod codec;
mod machine;

use alloc::{string::String, vec::Vec};
pub use codec::{decode, encode};
pub use machine::Machine;

/// The most that a request and its closing request can hold together.
pub const LIMIT: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// The request may be sent.
    Send,
    /// It is never sent again. The server is asked to settle it.
    Closing,
    /// Nothing can settle it.
    Lost,
    Done,
    Failed,
}
impl Phase {
    pub fn open(self) -> bool {
        matches!(self, Self::Send | Self::Closing)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Failure {
    pub code: String,
    pub message: String,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Record {
    pub id: String,
    pub mutation: String,
    /// Empty when nobody is signed in.
    pub owner: String,
    /// The order of the sends.
    pub place: u32,
    pub since: i64,
    pub send_until: i64,
    pub close_until: i64,
    pub request: String,
    pub closing: Option<String>,
    pub phase: Phase,
    /// A server may have an attempt.
    pub may_have: bool,
    /// How often the request was sent.
    pub attempts: u32,
    pub refusal: Option<Failure>,
    pub answer: Option<String>,
    /// The app has seen how it ended.
    pub seen: bool,
}
impl Record {
    pub fn new(
        id: String,
        mutation: String,
        owner: String,
        since: i64,
        send_until: i64,
        request: String,
    ) -> Self {
        Self {
            id,
            mutation,
            owner,
            place: 0,
            since,
            send_until,
            close_until: send_until,
            request,
            closing: None,
            phase: Phase::Send,
            may_have: false,
            attempts: 0,
            refusal: None,
            answer: None,
            seen: false,
        }
    }
}

/// What the app reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// A launch would find it. No server has it.
    Waiting,
    /// Its first save or its first attempt is under way.
    Sending,
    /// A server may have it.
    Checking,
    Closing,
    Lost,
    Done,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Call {
    Request,
    Closing,
}
/// How a call ended.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum End {
    /// No server has this attempt.
    Unsent,
    /// It proves nothing.
    Lost,
    /// The server's answer to a request, or the result that a closing call returned.
    Answer(String),
    Refused(Failure),
    /// The server closed the id. The work was not done and will not be.
    None,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    Done(String),
    Failed(Failure),
    Lost,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    Save(Record),
    Remove(String),
    Start {
        id: String,
        call: Call,
        request: String,
    },
    Cancel(String),
    Tell {
        id: String,
        outcome: Outcome,
    },
    Wake(i64),
    Unreadable(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    /// The first input. Each record is its key and its text.
    Launch {
        records: Vec<(String, String)>,
        owner: String,
        now: i64,
    },
    /// The person asked for it. `queue`: also while another one is open.
    Send {
        record: Record,
        queue: bool,
        now: i64,
    },
    /// The end of the `Save` or `Remove` of this id. After a failure, a launch may read either record.
    Stored {
        id: String,
        succeeded: bool,
        now: i64,
    },
    Ended {
        id: String,
        end: End,
        now: i64,
    },
    Time(i64),
    /// The app set the mutation to `none`.
    Forget {
        mutation: String,
        now: i64,
    },
    Owner {
        owner: String,
        now: i64,
    },
    /// The turn that gave the app this end is over.
    Told {
        id: String,
        now: i64,
    },
}
