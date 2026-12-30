//! What a followed MIDI clock says (LLP 1125 D9): its tempo from a window of tick stamps, and
//! its position from the ticks counted since Start or Continue.
use super::segment::Segment;
use std::collections::VecDeque;

/// The most ticks a second that give a tempo.
const TICKS_PER_SECOND: f64 = 1000.;
/// Tick stamps the tempo window holds (two beats).
pub(super) const WINDOW: usize = 48;
/// Ticks the window needs before it says a tempo.
const MIN_TICKS: usize = 13;
/// A gap between ticks, ms, past which the window starts over (a tick at
/// 5 bpm).
const GAP: f64 = 500.0;

/// What one delivery's messages said, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Heard {
    /// Start or Continue: beat `beat` falls at `at`.
    Start { at: f64, beat: f64 },
    /// Stop.
    Stop,
    /// A run of ticks ended: the anchor it gives.
    Anchor(Segment),
}

/// The input a sequence follows, and what its clock has said.
#[derive(Clone, Debug)]
pub(super) struct Follow {
    /// The input's id.
    pub(super) input: String,
    stamps: VecDeque<f64>,
    /// The window's tempo, once it said one.
    estimate: Option<f64>,
    /// `bpm=`: the tempo before the first estimate.
    pub(super) prior: f64,
    /// `from=`: where Start puts the clock.
    pub(super) from: f64,
    /// Started (or continued) and not stopped since.
    running: bool,
    /// The beat of the first tick after Start or Continue.
    base: f64,
    /// Ticks since Start or Continue.
    next: f64,
    /// Song Position since the last Stop, in beats.
    spp: Option<f64>,
    /// Where the last Stop held the clock, in beats.
    pub(super) held: Option<f64>,
    last_tick: Option<f64>,
    /// The last message's stamp.
    pub(super) last: f64,
    /// The latest anchor or start, for `exactTransport`'s answer.
    pub(super) seen: Option<Segment>,
}

impl Follow {
    pub(super) fn new(input: &str, prior: f64, from: f64) -> Follow {
        Follow {
            input: input.to_string(),
            stamps: VecDeque::new(),
            estimate: None,
            prior,
            from,
            running: false,
            base: 0.0,
            next: 0.0,
            spp: None,
            held: None,
            last_tick: None,
            last: 0.0,
            seen: None,
        }
    }

    /// The beat the ticks counted since Start reached (`from` before one).
    pub(super) fn position(&self) -> f64 {
        if self.next > 0.0 {
            self.base + (self.next - 1.0) / 24.0
        } else {
            self.base
        }
    }

    /// The tempo: the estimate, else the prior.
    pub(super) fn tempo(&self) -> f64 {
        self.estimate.unwrap_or(self.prior)
    }

    /// One tick's stamp into the window (LLP 1125 D9).
    fn stamp(&mut self, at: f64) {
        let prev = self.stamps.back().copied();
        if prev.is_some_and(|p| at < p || at - p > GAP) {
            self.stamps.clear();
        }
        self.stamps.push_back(at);
        if self.stamps.len() > WINDOW {
            let mut removed = self.stamps.pop_front();
            // The window's first tick stays packet-leading.
            while self.stamps.len() > 1 && self.stamps.front().copied() == removed {
                removed = self.stamps.pop_front();
            }
        }
        let n = self.stamps.len();
        let elapsed = at - self.stamps[0];
        let leading = prev.is_none_or(|p| at > p);
        if leading && n >= MIN_TICKS && elapsed > 0.0 {
            let bpm = 60000.0 * (n - 1) as f64 / (elapsed * 24.0);
            if bpm * 24.0 / 60.0 <= TICKS_PER_SECOND {
                self.estimate = Some(bpm);
            }
        }
    }

    /// The anchor at the last tick.
    fn anchor(&self) -> Segment {
        Segment {
            at: self.last_tick.unwrap_or(0.0),
            beat: self.base + (self.next - 1.0) / 24.0,
            bpm: self.tempo(),
        }
    }

    /// One delivery's clock messages, `(stamp, bytes)` each, in arrival
    /// order: what they said, a run of ticks ending at each transport
    /// message and at the delivery's end.
    pub(super) fn feed(&mut self, msgs: &[(f64, Vec<u8>)]) -> Vec<Heard> {
        let (mut out, mut run) = (Vec::new(), false);
        for (at, data) in msgs {
            let at = *at;
            let status = data.first().copied().unwrap_or(0);
            if status == 0xF8 {
                self.stamp(at);
                if self.running {
                    self.next += 1.0;
                    run = true;
                }
                self.last_tick = Some(at);
                continue;
            }
            if run && matches!(status, 0xFA..=0xFC) {
                run = false;
                out.push(Heard::Anchor(self.anchor()));
                self.seen = Some(self.anchor());
            }
            match status {
                0xFA | 0xFB => {
                    let interval = 60000.0 / (24.0 * self.tempo());
                    let start = match self.last_tick {
                        Some(l) if at >= l && at - l <= GAP => (l + interval).max(at),
                        _ => at,
                    };
                    self.base = if status == 0xFB {
                        self.spp.or(self.held).unwrap_or(0.0)
                    } else {
                        self.from
                    };
                    (self.next, self.running, self.spp, self.held) = (0.0, true, None, None);
                    out.push(Heard::Start {
                        at: start,
                        beat: self.base,
                    });
                    self.seen = Some(Segment {
                        at: start,
                        beat: self.base,
                        bpm: self.tempo(),
                    });
                }
                0xFC if self.running => {
                    self.held = Some(self.base + self.next / 24.0);
                    (self.running, self.spp) = (false, None);
                    out.push(Heard::Stop);
                }
                0xF2 if data.len() == 3 && !self.running => {
                    let sixteenths = (u32::from(data[2]) << 7) | u32::from(data[1]);
                    self.spp = Some(f64::from(sixteenths) / 4.0);
                }
                _ => {}
            }
        }
        if run {
            out.push(Heard::Anchor(self.anchor()));
            self.seen = Some(self.anchor());
        }
        out
    }
}
