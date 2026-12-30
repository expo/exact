/// How far ahead of its clock the runner issues a sequence's hits, ms.
pub const LOOKAHEAD: f64 = 1000.0;
/// A fill is due when this much of its window is left, ms: a host whose main thread stalls for
/// up to this long starts every step on time. A stall of up to twice this long starts the missed
/// steps late, and a longer one is reported.
pub const REFILL: f64 = 500.0;

/// A stretch of one tempo: beat `beat` falls at `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// Runner time, ms.
    pub at: f64,
    /// The beat at `at`.
    pub beat: f64,
    /// Beats a minute.
    pub bpm: f64,
}

impl Segment {
    /// When beat `b` falls.
    pub fn time(&self, b: f64) -> f64 {
        self.at + (b - self.beat) * 60000.0 / self.bpm
    }

    /// The beat at time `t`.
    pub fn beat_at(&self, t: f64) -> f64 {
        self.beat + (t - self.at) * self.bpm / 60000.0
    }
}
