//! The streams that an app's Rust provider sends to a page (LLP 1172.008.003 D3). The build compiles
//! this file into the provider's own crate if `module.contract` declares a stream. The module has
//! one thread, so a value is sent only while a call runs, and the worker takes it after that call.
use super::{
    json,
    module::{Context, Json},
    stream::{self, Line},
};
use std::{collections::BTreeMap, sync::Arc};

struct Output(Arc<Line>);

impl stream::Output for Output {
    fn send(&self, value: Json) -> bool {
        self.0.send(value).is_some()
    }

    fn closed(&self) -> bool {
        self.0.closed()
    }

    fn on_close(&self, hook: stream::Hook) {
        self.0.on_close(hook);
    }
}

/// The open streams, by the numbers that the page gave them.
pub struct Streams(BTreeMap<u32, Arc<Line>>);

impl Streams {
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// `capacity` is 0 for a stream that keeps every value. Its `send` cannot wait for the page,
    /// which takes nothing before the call returns, so the values wait in memory.
    pub fn open(&mut self, id: u32, capacity: u32) -> impl FnOnce(Context<'_>) -> Context<'_> {
        let line = Arc::new(match capacity {
            0 => Line::new(u32::MAX, true),
            _ => Line::new(capacity, false),
        });
        self.0.insert(id, line.clone());
        move |mut context| {
            context.output = Some(Arc::new(Output(line)));
            context
        }
    }

    /// The page reads the stream no more, or the function that opened it has failed.
    pub fn close(&mut self, id: u32) {
        if let Some(line) = self.0.remove(&id) {
            line.close();
        }
    }

    /// What the page has to hear next: `[id, value]`, `[id]` when the last sender is gone, or
    /// `[id, null, reason]` when JSON cannot carry the value.
    pub fn next(&mut self) -> Option<String> {
        let ready = self.0.iter().find_map(|(&id, line)| match line.pop() {
            Some(value) => Some((id, Some(value))),
            None => (Arc::strong_count(line) == 1).then_some((id, None)),
        });
        let (id, value) = ready?;
        Some(match value.map(|value| json::write(&value)) {
            Some(Ok(value)) => format!("[{id},{value}]"),
            Some(Err(reason)) => {
                self.close(id);
                let reason = json::write(&Json::String(reason)).unwrap_or_default();
                format!("[{id},null,{reason}]")
            }
            None => {
                self.0.remove(&id);
                format!("[{id}]")
            }
        })
    }
}
