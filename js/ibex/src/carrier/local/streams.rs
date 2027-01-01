//! What the session actor asks about the streams of its script.
use super::*;

impl Host {
    /// The streams that the script has open.
    pub(crate) fn streams(&self) -> impl Iterator<Item = u64> + '_ {
        self.streams.keys().copied()
    }

    /// Whether the script waits for a value of this stream, or `None` once it is closed.
    pub(crate) fn reads(&self, stream: u64) -> Option<bool> {
        let reading = self.streams.get(&stream)?;
        Some(self.pending.contains_key(&reading.asked))
    }

    /// The stream whose value this request asked for last.
    pub(crate) fn stream_of(&self, request: u64) -> Option<u64> {
        let mut streams = self.streams.iter();
        streams.find_map(|(id, reading)| (reading.asked == request).then_some(*id))
    }
}
