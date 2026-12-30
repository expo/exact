//! A sequence that follows a MIDI input's clock (LLP 1125 D9). It waits until Start or Continue,
//! its beats fall where the ticks put them, and each delivery issues the hits up to the next one.
use super::super::clock::{Follow, Heard};
use super::super::midi::{Midi, HOLD};
use super::*;
use exact_core_plan::host_facts;

/// How far a new anchor may move a hit that can still be taken back before the hits are issued
/// again, ms.
const DRIFT: f64 = 2.;

impl Voices {
    /// Applies the clocks that `play` names. Whether the sequence follows one of them.
    pub(super) fn route(
        &mut self,
        now: f64,
        clock: &str,
        clock_out: &str,
        pattern: &Pattern,
        ops: &mut Vec<Op>,
    ) -> Result<bool, Failure> {
        let midi = self.midi.as_deref_mut().unwrap();
        midi.check(clock, clock_out)?;
        let followed = midi.follow.as_ref().map_or("", |f| &f.input);
        if followed != clock {
            if self.transport.take().is_some() {
                // Another clock is a restart, with what sounds playing on.
                self.restart(now, Cut::Edit, ops);
            }
            self.midi.as_deref_mut().unwrap().unfollow();
        }
        let midi = self.midi.as_deref_mut().unwrap();
        let beat = match &self.transport {
            Some(Transport::Playing(t)) => t.anchor.beat_at(now),
            _ => pattern.start,
        };
        midi.clock_to(clock_out, (beat * 24.).ceil(), now);
        if clock.is_empty() {
            return Ok(false);
        }
        let new = || Follow::new(clock, pattern.bpm, pattern.start);
        let follow = midi.follow.get_or_insert_with(new);
        (follow.prior, follow.from) = (pattern.bpm, pattern.start);
        Ok(true)
    }

    /// Takes back the hits that `cut` names. The voices that play on belong to no beat of the
    /// next start.
    fn restart(&mut self, now: f64, cut: Cut, ops: &mut Vec<Op>) {
        self.retract(now, cut, ops);
        let midi = self.midi.as_deref_mut().unwrap();
        midi.end_run();
        for voice in &mut self.voices {
            voice.beat = voice.beat.map(|_| f64::NEG_INFINITY);
        }
    }

    /// Issues what the followed clock has said since the last turn.
    pub(super) fn follow(
        &mut self,
        plan: &Plan,
        now: f64,
        pattern: Pattern,
        ops: &mut Vec<Op>,
    ) -> Result<(), Failure> {
        let midi = self.midi.as_deref_mut().unwrap();
        let heard = core::mem::take(&mut midi.heard);
        let follow = midi.follow.as_ref().unwrap();
        // The beats more than one behind the ticks have played or never will.
        let (tempo, floor) = (follow.tempo(), follow.position() - 1.);
        let mut playing = match self.transport.take() {
            Some(Transport::Playing(t)) => Some(t),
            _ => None,
        };
        let mut edit = None;
        if let Some(t) = playing.as_mut().filter(|t| t.pattern != pattern) {
            t.pattern = pattern.clone();
            t.until = t.until.min(now);
            midi.issued.retain(|(_, at)| *at <= now);
            self.retract(now, Cut::Edit, ops);
            edit = Some(now);
        }
        for heard in heard {
            match heard {
                Heard::Start { at, beat } => {
                    // A hit that is due as the clock starts again belongs to the new start.
                    self.restart(now, Cut::Clock(now.next_down()), ops);
                    playing = Some(Box::new(Playing {
                        pattern: pattern.clone(),
                        anchor: Segment {
                            at,
                            beat,
                            bpm: tempo,
                        },
                        until: at,
                    }));
                }
                Heard::Stop => {
                    self.restart(now, Cut::Stop, ops);
                    playing = None;
                }
                Heard::Anchor(anchor) => {
                    if let Some(t) = &mut playing {
                        self.anchor(now, t, anchor, ops);
                    }
                }
            }
        }
        let midi = self.midi.as_deref_mut().unwrap();
        midi.issued.retain(|((beat, _), _)| *beat >= floor);
        let Some(mut playing) = playing else {
            self.transport = Some(Transport::Waiting);
            return Ok(());
        };
        let end = midi.horizon.max(playing.until);
        // An edit can move a step to another place in its track, so it leaves out what has started
        // by the beat alone.
        let started = midi.issued.iter().filter(|_| edit.is_some());
        let started = started.map(|((beat, _), _)| *beat);
        let started = started.fold(f64::NEG_INFINITY, f64::max);
        let mut hits = playing.hits(playing.until, end, None)?;
        hits.retain(|(_, beat, step)| {
            let place = (*beat, step.id);
            *beat >= floor
                && *beat > started
                && midi.issued.iter().all(|(issued, _)| *issued != place)
        });
        let new = hits.iter().map(|(at, beat, step)| ((*beat, step.id), *at));
        midi.issued.extend(new);
        self.issue(plan, now, playing.anchor, hits, edit, ops)?;
        playing.until = end;
        self.transport = Some(Transport::Playing(playing));
        Ok(())
    }

    /// Takes a new anchor, unless it moves no hit that can still be taken back.
    fn anchor(&mut self, now: f64, playing: &mut Playing, new: Segment, ops: &mut Vec<Op>) {
        let midi = self.midi.as_deref_mut().unwrap();
        let (old, edge) = (playing.anchor, now + HOLD);
        let (band, mut from) = (old.beat_at(edge), old.beat_at(playing.until));
        let last = from.max(old.beat_at(midi.horizon));
        if [band, last]
            .iter()
            .all(|beat| (new.time(*beat) - old.time(*beat)).abs() <= DRIFT)
        {
            return;
        }
        if from > band {
            // An older anchor may have put a beat that is taken back before the hold's end.
            let taken = midi.issued.iter().filter(|(_, at)| *at > edge);
            from = taken.map(|((beat, _), _)| *beat).fold(band, f64::min);
            midi.issued.retain(|(_, at)| *at <= edge);
            self.retract(now, Cut::Clock(edge), ops);
        }
        playing.anchor = new;
        playing.until = new.time(from);
    }
}

impl Midi {
    /// What `exactTransport()` answers for a sequence that follows a clock: `before` again,
    /// until its words change, its tempo moves by half a beat a minute, or its line is off by
    /// half a tick.
    pub(super) fn position(
        &self,
        playing: bool,
        counting: bool,
        before: Option<&host_facts::Transport>,
    ) -> Option<host_facts::Transport> {
        let follow = self.follow.as_ref()?;
        let last = before.map_or((0., 0.), |b| (b.anchor_at, b.anchor_beat));
        let (anchor_at, anchor_beat) = follow.seen.map_or(last, |seen| (seen.at, seen.beat));
        let next = host_facts::Transport {
            playing,
            counting,
            background: false,
            external: true,
            waiting: !playing,
            clock_stopped: !playing && follow.held.is_some(),
            bpm: (follow.tempo() * 10.).round() / 10.,
            anchor_at,
            anchor_beat,
        };
        let holds = |b: &&host_facts::Transport| {
            let line = Segment {
                at: b.anchor_at,
                beat: b.anchor_beat,
                bpm: b.bpm,
            };
            let words =
                |t: &host_facts::Transport| (t.external, t.playing, t.counting, t.clock_stopped);
            words(b) == words(&next)
                && (b.bpm - next.bpm).abs() < 0.5
                && (line.beat_at(anchor_at) - anchor_beat).abs() <= 1. / 48.
        };
        Some(before.filter(holds).cloned().unwrap_or(next))
    }
}
