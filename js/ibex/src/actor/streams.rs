//! Which calls a module stream of the actor belongs to. The turn that opens one need not be a
//! turn of its reader: a timer, a socket or the reply to another call can let the reader go on.
use super::*;

impl IbexActorRuntime {
    /// The calls that can have opened the stream of this request, as of the turn that made it. The
    /// stream ends with the last of them. Empty for another request, and for a stream that is
    /// closed or that no call waits for.
    pub fn stream_callers(&self, operation: &ActorOperation) -> &[ActorTicket] {
        let callers = self.streams.get(&operation.1);
        callers.map_or(&[], Vec::as_slice)
    }

    /// An iterator's own turn opens streams for it. In any other turn each call that waits for
    /// something else than its own stream can have gone on.
    pub(super) fn claim_streams(&mut self, host: &Host) {
        self.streams
            .retain(|stream, _| host.reads(*stream).is_some());
        let opened: Vec<_> = host
            .streams()
            .filter(|stream| !self.streams.contains_key(stream))
            .collect();
        if opened.is_empty() {
            return;
        }
        let pending = &self.realm.as_ref().unwrap().pending;
        let subject = pending.iter().find(|p| Some(p.ticket.id) == self.subject);
        let callers: Vec<_> = match subject {
            Some(call) if call.reader.is_some() => vec![call.ticket.clone()],
            _ => pending
                .iter()
                .filter(|call| {
                    let waits = call.reader.as_ref().is_none_or(|reader| reader.waiting);
                    waits && !self.reads_stream(&call.ticket, host)
                })
                .map(|call| call.ticket.clone())
                .collect(),
        };
        let claimed = opened.into_iter().map(|stream| (stream, callers.clone()));
        self.streams.extend(claimed);
    }

    /// Whether this call waits for a value of a stream that is surely its own.
    fn reads_stream(&self, call: &ActorTicket, host: &Host) -> bool {
        let mut streams = self.streams.iter();
        streams.any(|(stream, callers)| {
            callers.as_slice() == [call.clone()] && host.reads(*stream) == Some(true)
        })
    }

    /// The call whose turn starts with the reply to this request, if it is known.
    pub(super) fn answered(&self, host: &Host, request: u64) -> Option<u64> {
        match self.streams.get(&host.stream_of(request)?)?.as_slice() {
            [call] => Some(call.id),
            _ => None,
        }
    }
}
