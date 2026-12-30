use super::segment::{Segment, LOOKAHEAD, REFILL};
use super::*;

#[cfg(exact_engine_development)]
mod follow;

#[derive(Clone)]
pub(super) enum Transport {
    Playing(Box<Playing>),
    /// It follows a clock that has not started, or has stopped.
    #[cfg(exact_engine_development)]
    Waiting,
    /// Its inputs were refused, or the app went to the background. It stays silent until its
    /// gate closes.
    Stopped,
}

#[derive(Clone)]
pub(super) struct Playing {
    pattern: Pattern,
    anchor: Segment,
    /// Where the issued hits end, ms.
    until: f64,
}

/// The committed inputs without the plan's values, so that a host may share its voices between
/// threads.
#[derive(Clone, PartialEq)]
struct Pattern {
    bpm: f64,
    start: f64,
    intro: Vec<Step>,
    /// Each track's length in beats, and its steps.
    tracks: Vec<(f64, Vec<Step>)>,
}

#[derive(Clone, PartialEq)]
struct Step {
    /// Its track and its place there.
    #[cfg(exact_engine_development)]
    id: u32,
    #[cfg(exact_engine_development)]
    note: Option<midi::Note>,
    impact: Option<&'static str>,
    beat: f64,
    src: String,
    gain: f64,
}

/// What an edit keeps of the schedule it replaces.
struct Edit {
    anchor: Segment,
    /// The last beat that has started.
    started: f64,
}

/// The hits that are taken back.
#[derive(Clone, Copy)]
enum Cut {
    /// All of them.
    Stop,
    /// Those that have not started.
    Edit,
    /// Those that start after this time, for what a followed clock said.
    #[cfg(exact_engine_development)]
    Clock(f64),
}

/// One hit: its time, its beat and its step.
type Hit<'a> = (f64, f64, &'a Step);

type Failure = &'static str;

/// Why hits are dropped when a refill comes too late for them.
pub(crate) const STALLED: Failure = "Sequence fell behind its clock";

fn number(v: &Value) -> Result<f64, Failure> {
    v.as_number()
        .filter(|x| x.is_finite())
        .ok_or("Invalid sequence number")
}

fn list(v: &Value) -> Result<&[Value], Failure> {
    let Value::List(items) = v else {
        return Err("Invalid sequence list");
    };
    Ok(items.as_slice())
}

fn fields(v: &Value) -> Result<&[Value], Failure> {
    let Value::Record(items) = v else {
        return Err("Invalid sequence record");
    };
    Ok(items.as_slice())
}

/// The note of a step whose fields are `values`, on a track that sends to `output`.
#[cfg(exact_engine_development)]
fn note(output: &str, values: [&Value; 4]) -> Result<Option<midi::Note>, Failure> {
    let [key, velocity, channel, beats] = values;
    if output.is_empty() || number(key)? == -1. {
        return Ok(None);
    }
    let byte = |value: &Value, low: f64, high: f64| {
        let value = number(value)?;
        if value.fract() != 0. || !(low..=high).contains(&value) {
            return Err("A step's note is 0 to 127, its velocity 1 to 127 and its channel 0 to 15");
        }
        Ok(value as u8)
    };
    let beats = number(beats)?;
    if beats <= 0. {
        return Err("A step's note lasts more than 0 beats");
    }
    Ok(Some(midi::Note {
        output: output.into(),
        key: byte(key, 0., 127.)?,
        velocity: byte(velocity, 1., 127.)?,
        channel: byte(channel, 0., 15.)?,
        beats,
    }))
}

impl Pattern {
    /// Reads every step, so that one that cannot be played is refused before the count-in.
    fn read(
        plan: &Plan,
        [tracks, bpm, start, intro]: [&Value; 4],
        record_impacts: bool,
        #[cfg(exact_engine_development)] midi: Option<&midi::Midi>,
    ) -> Result<Self, Failure> {
        let bpm = number(bpm)?;
        let start = number(start)?;
        if !(30. ..=300.).contains(&bpm) || !(-4. ..=0.).contains(&start) {
            return Err("Unsupported sequence tempo or count-in");
        }
        // `_track` counts from 1; the count-in is 0 and sends no notes.
        let read = |span: f64, steps: &Value, _track: usize, _output: &str| {
            let steps = list(steps)?;
            if steps.len() > 128 {
                return Err("Too many sequence steps");
            }
            let mut result = Vec::with_capacity(steps.len());
            for (_index, step) in steps.iter().enumerate() {
                let [beat, src, gain, group, _key, _velocity, _channel, _beats, haptic] =
                    fields(step)?
                else {
                    return Err("Unsupported sequence step");
                };
                let beat = number(beat)?;
                let src = src.as_str().ok_or("Unsupported sequence step")?;
                let impact = match haptic.as_str() {
                    Some("") => None,
                    Some("impact-light") if record_impacts => Some("impact-light"),
                    Some("impact-medium") if record_impacts => Some("impact-medium"),
                    Some("impact-heavy") if record_impacts => Some("impact-heavy"),
                    _ => return Err("Unsupported sequence haptic"),
                };
                if beat < 0. || beat >= span || group.as_str() != Some("") {
                    return Err("Unsupported sequence step");
                }
                let gain = number(gain)?;
                #[cfg(exact_engine_development)]
                let note = note(_output, [_key, _velocity, _channel, _beats])?;
                #[cfg(exact_engine_development)]
                let sends = note.is_some();
                #[cfg(not(exact_engine_development))]
                let sends = false;
                if src.is_empty() && !sends {
                    continue;
                }
                if !src.is_empty() && !plan.sounds.iter().any(|row| plan.str(row.src) == src) {
                    return Err("Undeclared sound");
                }
                result.push(Step {
                    #[cfg(exact_engine_development)]
                    id: (_track * 128 + _index) as u32,
                    #[cfg(exact_engine_development)]
                    note,
                    impact,
                    beat,
                    src: src.to_owned(),
                    gain,
                });
            }
            Ok(result)
        };
        let intro = if start < 0. {
            read(-start, intro, 0, "")?
        } else {
            Vec::new()
        };
        let rows = list(tracks)?;
        if rows.len() > 32 {
            return Err("Too many sequence tracks");
        }
        let mut tracks = Vec::with_capacity(rows.len());
        for (index, track) in rows.iter().enumerate() {
            let [beats, loops, offset, output, steps] = fields(track)? else {
                return Err("Invalid sequence track");
            };
            let length = number(beats)?;
            let output = output.as_str().ok_or("Unsupported sequence track")?;
            #[cfg(exact_engine_development)]
            let sends = match midi {
                Some(midi) if !output.is_empty() && !midi.output(output) => {
                    return Err("A track's `output` names no connected MIDI output; connect it with `prefer midi.state granted midi.outputs`");
                }
                midi => midi.is_some(),
            };
            #[cfg(not(exact_engine_development))]
            let sends = false;
            if length < 0.25
                || number(loops)? != 0.
                || number(offset)? != 0.
                || (!output.is_empty() && !sends)
            {
                return Err("Unsupported sequence track");
            }
            tracks.push((length, read(length, steps, index + 1, output)?));
        }
        Ok(Self {
            bpm,
            start,
            intro,
            tracks,
        })
    }
}

impl Playing {
    /// The hits from `from` until `end`.
    fn hits(&self, from: f64, end: f64, edit: Option<Edit>) -> Result<Vec<Hit<'_>>, Failure> {
        let mut hits = Vec::new();
        let before = edit.as_ref().map_or(self.anchor, |edit| edit.anchor);
        let mut add = |base: f64, steps| -> Result<(), Failure> {
            let steps: &[Step] = steps;
            for step in steps {
                let beat = base + step.beat;
                let mut at = self.anchor.time(beat);
                if let Some(edit) = &edit {
                    // The new tempo can round a beat at the edit to either side of it, so the
                    // former times decide which beats are still to come.
                    if beat <= edit.started || edit.anchor.time(beat) < from {
                        continue;
                    }
                    at = at.max(from);
                }
                if from <= at && at < end {
                    if hits.len() == 256 {
                        return Err("Too many sequence hits");
                    }
                    hits.push((at, beat, step));
                }
            }
            Ok(())
        };
        add(self.pattern.start, &self.pattern.intro)?;
        for (length, steps) in &self.pattern.tracks {
            let first = (before.beat_at(from) / length).floor() as i64;
            let last = (self.anchor.beat_at(end) / length).ceil() as i64;
            for k in first.saturating_sub(1).max(0)..=last.saturating_add(1) {
                add(k as f64 * length, steps)?;
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(hits)
    }
}

impl Voices {
    #[cfg(exact_engine_development)]
    pub(crate) fn position(
        &self,
        now: f64,
        before: Option<&exact_core_plan::host_facts::Transport>,
    ) -> Option<exact_core_plan::host_facts::Transport> {
        let anchor = match self.transport.as_ref()? {
            Transport::Playing(t) => Some(t.anchor),
            Transport::Waiting => None,
            Transport::Stopped => return None,
        };
        let counting = self.count_in_end().is_some_and(|end| now < end);
        let midi = self.midi.as_deref();
        let followed = midi.and_then(|m| m.position(anchor.is_some(), counting, before));
        followed.or_else(|| {
            let anchor = anchor?;
            Some(exact_core_plan::host_facts::Transport {
                playing: true,
                counting,
                bpm: anchor.bpm,
                anchor_at: anchor.at,
                anchor_beat: anchor.beat,
                ..Default::default()
            })
        })
    }

    /// When beat 0 falls, for a tempo that began before it.
    #[cfg(exact_engine_development)]
    pub(crate) fn count_in_end(&self) -> Option<f64> {
        let Transport::Playing(t) = self.transport.as_ref()? else {
            return None;
        };
        (t.anchor.beat < 0.).then(|| t.anchor.time(0.))
    }

    /// Says whether the app is in the background, where a sequence stops. It starts again only
    /// after its gate has closed.
    pub fn set_sequence_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        if hidden && self.transport.is_some() {
            self.transport = Some(Transport::Stopped);
        }
    }

    /// When the next [`CoreEngine::take_sounds`] is due, ms on the session clock. The deliveries
    /// of a clock that the sequence follows are its wakes.
    pub fn next_sequence_wake(&self) -> Option<f64> {
        #[cfg(exact_engine_development)]
        if self.midi.as_ref().is_some_and(|m| m.follow.is_some()) {
            return None;
        }
        match &self.transport {
            Some(Transport::Playing(t)) => Some(t.until - REFILL),
            _ => None,
        }
    }

    /// Stops the sequence, and what it follows and sends.
    fn halt(&mut self, now: f64, ops: &mut Vec<Op>) {
        self.retract(now, Cut::Stop, ops);
        #[cfg(exact_engine_development)]
        if let Some(midi) = &mut self.midi {
            midi.end_run();
            midi.unfollow();
        }
    }

    fn retract(&mut self, now: f64, cut: Cut, ops: &mut Vec<Op>) {
        #[cfg(exact_engine_development)]
        if let Some(midi) = &mut self.midi {
            midi.retract(now, matches!(cut, Cut::Stop));
        }
        let after = match cut {
            Cut::Stop => f64::NEG_INFINITY,
            Cut::Edit => now,
            #[cfg(exact_engine_development)]
            Cut::Clock(after) => after,
        };
        self.voices.retain(|voice| {
            if voice.beat.is_none() || voice.start <= after {
                return true;
            }
            if voice.start > now || voice.active(now) {
                ops.push(Op::End {
                    id: voice.id,
                    at: now,
                });
                #[cfg(exact_engine_development)]
                if let Some(notes) = &mut self.notes {
                    match cut {
                        Cut::Stop => {}
                        Cut::Edit => notes.edited.push(voice.id),
                        Cut::Clock(_) => notes.clocked.push(voice.id),
                    }
                }
            }
            false
        });
    }

    pub(super) fn sequence(
        &mut self,
        plan: &Plan,
        now: f64,
        inputs: Result<Option<[Value; 6]>, Failure>,
        ops: &mut Vec<Op>,
    ) {
        let result = match (inputs, &self.transport) {
            (Ok(None), _) => {
                self.transport = None;
                self.halt(now, ops);
                return;
            }
            (Ok(Some(_)), None) if self.hidden => {
                self.transport = Some(Transport::Stopped);
                return;
            }
            (_, Some(Transport::Stopped)) => {
                self.halt(now, ops);
                return;
            }
            (Ok(Some(args)), _) => self.fill(plan, now, args, ops),
            (Err(reason), _) => Err(reason),
        };
        if let Err(reason) = result {
            self.transport = Some(Transport::Stopped);
            self.halt(now, ops);
            ops.push(Op::Dropped(reason));
        }
    }

    fn fill(
        &mut self,
        plan: &Plan,
        now: f64,
        [tracks, bpm, start, intro, clock, clock_out]: [Value; 6],
        ops: &mut Vec<Op>,
    ) -> Result<(), Failure> {
        let (Some(clock), Some(clock_out)) = (clock.as_str(), clock_out.as_str()) else {
            return Err("Invalid sequence clock");
        };
        #[cfg(exact_engine_development)]
        let external = self.midi.is_some();
        #[cfg(not(exact_engine_development))]
        let external = false;
        if !external && !(clock.is_empty() && clock_out.is_empty()) {
            return Err("External sequence clocks require MIDI");
        }
        #[cfg(exact_engine_development)]
        let impacts = self.notes.is_some();
        #[cfg(not(exact_engine_development))]
        let impacts = false;
        let pattern = Pattern::read(
            plan,
            [&tracks, &bpm, &start, &intro],
            impacts,
            #[cfg(exact_engine_development)]
            self.midi.as_deref(),
        )?;
        #[cfg(exact_engine_development)]
        if external && self.route(now, clock, clock_out, &pattern, ops)? {
            return self.follow(plan, now, pattern, ops);
        }
        let bpm = pattern.bpm;
        let mut edit = None;
        let mut playing = match self.transport.take() {
            Some(Transport::Playing(t)) if t.pattern == pattern => t,
            Some(Transport::Playing(mut t)) => {
                let started = (self.voices.iter())
                    .filter(|v| v.start <= now)
                    .filter_map(|v| v.beat)
                    .fold(f64::NEG_INFINITY, f64::max);
                edit = Some(Edit {
                    anchor: t.anchor,
                    started,
                });
                if bpm != t.anchor.bpm {
                    let beat = t.anchor.beat_at(now);
                    t.anchor = Segment { at: now, beat, bpm };
                }
                t.pattern = pattern;
                t.until = t.until.min(now);
                t
            }
            _ => Box::new(Playing {
                anchor: Segment {
                    at: now,
                    beat: pattern.start,
                    bpm,
                },
                pattern,
                until: now,
            }),
        };
        if now >= playing.until - REFILL {
            let end = now + LOOKAHEAD;
            let from = playing.until.max(now - REFILL);
            let edited = edit.is_some().then_some(now);
            let hits = playing.hits(from, end, edit)?;
            if from > playing.until {
                ops.push(Op::Dropped(STALLED));
            }
            if edited.is_some() {
                self.retract(now, Cut::Edit, ops);
            }
            self.issue(plan, now, playing.anchor, hits, edited, ops)?;
            playing.until = end;
        }
        #[cfg(exact_engine_development)]
        if let Some(midi) = &mut self.midi {
            midi.ticks(playing.anchor, playing.until)?;
        }
        self.transport = Some(Transport::Playing(playing));
        Ok(())
    }

    /// Issues `hits`, which an edit at `_edit` may have taken back.
    fn issue(
        &mut self,
        plan: &Plan,
        now: f64,
        _anchor: Segment,
        hits: Vec<Hit<'_>>,
        _edit: Option<f64>,
        ops: &mut Vec<Op>,
    ) -> Result<(), Failure> {
        for (at, beat, step) in hits {
            #[cfg(exact_engine_development)]
            if let (Some(midi), Some(note)) = (&mut self.midi, &step.note) {
                let span = (at.max(now), _anchor.time(beat + note.beats));
                midi.note(note, (beat, step.id), span, _edit)?;
            }
            if step.src.is_empty() {
                continue;
            }
            let args = [
                Value::str(&step.src),
                Value::Number(at),
                Value::Number(step.gain),
            ];
            let prior = self.next;
            self.apply(plan, now, None, "playSound", &args, ops);
            if self.next != prior {
                let voice = self.voices.last_mut().unwrap();
                voice.beat = Some(beat);
                #[cfg(exact_engine_development)]
                if let (Some(notes), Some(impact)) = (&mut self.notes, step.impact) {
                    notes.impacts.push((voice.id, impact));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Value::Number as N;

    fn step(beat: f64, src: &str, gain: f64) -> Value {
        Value::record(vec![
            N(beat),
            Value::str(src),
            N(gain),
            Value::str(""),
            N(-1.),
            N(0.),
            N(9.),
            N(0.1),
            Value::str(""),
        ])
    }

    fn track(beats: f64, steps: Vec<Value>) -> Value {
        Value::record(vec![
            N(beats),
            N(0.),
            N(0.),
            Value::str(""),
            Value::list(steps),
        ])
    }

    #[test]
    fn independent_loops_and_clock_windows() {
        let mut builder = exact_plan::builder::PlanBuilder::new(0, 0);
        for name in ["kick", "hat", "clap"] {
            builder.sound(name, 480, 48000, 1, "");
        }
        let args = [
            Value::list(vec![
                track(4., vec![step(0., "kick", 1.), step(2.5, "kick", 0.8)]),
                track(1., vec![step(0.5, "hat", 0.35)]),
                track(3., vec![step(2., "clap", 0.7)]),
            ]),
            N(120.),
            N(0.),
            Value::list(vec![]),
            Value::str(""),
            Value::str(""),
        ];
        let mut voices = Voices::default();
        let mut ops = Vec::new();
        for now in [0., 250., 500., 1000., 1500., 2000.] {
            voices.sequence(builder.plan(), now, Ok(Some(args.clone())), &mut ops);
        }
        let hits: Vec<_> = ops
            .iter()
            .map(|op| match op {
                Op::Play { src, at, gain, .. } => (src.as_str(), *at, *gain),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            hits,
            [
                ("kick", 0., 1.),
                ("hat", 250., 0.35),
                ("hat", 750., 0.35),
                ("clap", 1000., 0.7),
                ("kick", 1250., 0.8),
                ("hat", 1250., 0.35),
                ("hat", 1750., 0.35),
                ("kick", 2000., 1.),
                ("hat", 2250., 0.35),
                ("clap", 2500., 0.7),
                ("hat", 2750., 0.35)
            ]
        );
        assert_eq!(voices.next_sequence_wake(), Some(2500.));
        let mut end = Vec::new();
        voices.sequence(builder.plan(), 2250., Ok(None), &mut end);
        assert_eq!(voices.next_sequence_wake(), None);
        assert_eq!(
            end,
            [
                Op::End { id: 9, at: 2250. },
                Op::End { id: 10, at: 2250. },
                Op::End { id: 11, at: 2250. }
            ]
        );
    }

    /// A sequence of one kick a beat, from beat 0.
    fn beats(bpm: f64, gain: f64) -> Result<Option<[Value; 6]>, Failure> {
        Ok(Some([
            Value::list(vec![track(1., vec![step(0., "kick", gain)])]),
            N(bpm),
            N(0.),
            Value::list(vec![]),
            Value::str(""),
            Value::str(""),
        ]))
    }

    fn kicks() -> exact_plan::builder::PlanBuilder {
        let mut builder = exact_plan::builder::PlanBuilder::new(0, 0);
        builder.sound("kick", 4800, 48000, 1, "");
        builder
    }

    #[test]
    fn an_edit_on_a_beat_neither_repeats_nor_loses_it() {
        let builder = kicks();
        // Rounding puts the first new time of the beat after the edit, or before it.
        let mut moved = [false; 2];
        for bpm in 30..=300 {
            for beat in 1..=20 {
                let bpm = bpm as f64;
                let old = Segment {
                    at: 0.,
                    beat: 0.,
                    bpm,
                };
                let on = old.time(beat as f64);
                for now in [on, on.next_down()] {
                    let new = Segment {
                        at: now,
                        beat: old.beat_at(now),
                        bpm: 125.,
                    };
                    moved[0] |= new.time(beat as f64) > now;
                    moved[1] |= new.time(beat as f64) < now;
                    let mut voices = Voices::default();
                    let mut ops = Vec::new();
                    let mut clock = 0.;
                    voices.sequence(builder.plan(), clock, beats(bpm, 1.), &mut ops);
                    while voices.next_sequence_wake().unwrap() < now {
                        clock = voices.next_sequence_wake().unwrap();
                        voices.sequence(builder.plan(), clock, beats(bpm, 1.), &mut ops);
                    }
                    // Two edits at one time are one edit.
                    voices.sequence(builder.plan(), now, beats(125., 1.), &mut ops);
                    voices.sequence(builder.plan(), now, beats(125., 0.5), &mut ops);
                    let mut starts = Vec::new();
                    for op in ops {
                        match op {
                            Op::Play { id, at, .. } => starts.push((id, at)),
                            Op::End { id, .. } => starts.retain(|s| s.0 != id),
                            other => panic!("{other:?}"),
                        }
                    }
                    let near = starts.iter().filter(|s| (s.1 - on).abs() < 1.).count();
                    assert_eq!(near, 1, "{bpm} bpm, beat {beat}, at {now}: {starts:?}");
                }
            }
        }
        assert_eq!(moved, [true; 2]);
    }

    #[test]
    fn a_refused_sequence_stays_stopped_until_its_gate_closes() {
        let builder = kicks();
        let mut voices = Voices::default();
        let mut turn = |now, inputs| {
            let mut ops = Vec::new();
            voices.sequence(builder.plan(), now, inputs, &mut ops);
            (ops, voices.next_sequence_wake())
        };
        assert_eq!(turn(0., beats(120., 1.)).0.len(), 2);
        let refused = "Unsupported sequence tempo or count-in";
        assert_eq!(
            turn(550., beats(0., 1.)),
            // The kick at 500 still sounds.
            (
                vec![Op::End { id: 2, at: 550. }, Op::Dropped(refused)],
                None
            )
        );
        assert_eq!(turn(700., beats(0., 1.)), (vec![], None));
        assert_eq!(turn(800., beats(120., 1.)), (vec![], None));
        assert_eq!(turn(900., Ok(None)), (vec![], None));
        assert_eq!(turn(1000., beats(120., 1.)).0.len(), 2);
    }

    #[test]
    fn a_background_stop_lasts_until_the_gate_closes() {
        fn shared<T: Send>(_: &T) {}
        let builder = kicks();
        let mut voices = Voices::default();
        shared(&voices);
        let turn = |voices: &mut Voices, now, inputs| {
            let mut ops = Vec::new();
            voices.sequence(builder.plan(), now, inputs, &mut ops);
            ops
        };
        assert_eq!(turn(&mut voices, 0., beats(120., 1.)).len(), 2);
        voices.set_sequence_hidden(true);
        assert_eq!(voices.next_sequence_wake(), None);
        assert_eq!(
            turn(&mut voices, 50., beats(120., 1.)),
            [Op::End { id: 1, at: 50. }, Op::End { id: 2, at: 50. }]
        );
        voices.set_sequence_hidden(false);
        assert_eq!(turn(&mut voices, 100., beats(120., 1.)), []);
        assert_eq!(turn(&mut voices, 200., Ok(None)), []);
        assert_eq!(turn(&mut voices, 300., beats(120., 1.)).len(), 2);
        // A gate that opens in the background starts nothing, then or later.
        turn(&mut voices, 400., Ok(None));
        voices.set_sequence_hidden(true);
        assert_eq!(turn(&mut voices, 500., beats(120., 1.)), []);
        voices.set_sequence_hidden(false);
        assert_eq!(turn(&mut voices, 600., beats(120., 1.)), []);
        assert_eq!(voices.next_sequence_wake(), None);
    }

    #[test]
    fn a_late_wake_starts_recent_hits_and_reports_a_longer_stall() {
        let builder = kicks();
        let mut voices = Voices::default();
        let mut turn = |now| {
            let mut ops = Vec::new();
            voices.sequence(builder.plan(), now, beats(120., 1.), &mut ops);
            ops.iter()
                .map(|op| match op {
                    Op::Play { at, .. } => Ok(*at),
                    Op::Dropped(reason) => Err(*reason),
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(turn(0.), [Ok(0.), Ok(500.)]);
        assert_eq!(turn(1200.), [Ok(1200.), Ok(1500.), Ok(2000.)]);
        assert_eq!(
            turn(60_200.),
            [
                Err("Sequence fell behind its clock"),
                Ok(60_200.),
                Ok(60_500.),
                Ok(61_000.)
            ]
        );
    }

    #[test]
    fn sound_commands_leave_the_steps_still_to_start() {
        let builder = kicks();
        let mut voices = Voices::default();
        let mut ops = Vec::new();
        voices.sequence(builder.plan(), 0., beats(120., 1.), &mut ops);
        ops.clear();
        let quiet = [Value::NONE, N(0.)];
        voices.apply(builder.plan(), 50., None, "setSounds", &quiet, &mut ops);
        voices.apply(builder.plan(), 50., None, "stopSounds", &[], &mut ops);
        assert!(
            matches!(ops[..], [Op::Set { id: 1, .. }, Op::End { id: 1, .. }]),
            "{ops:?}"
        );
    }

    #[test]
    fn an_edit_at_a_late_wake_keeps_the_missed_hits_and_reports_a_stall() {
        let builder = kicks();
        let turn = |voices: &mut Voices, now, bpm, gain| {
            let mut ops = Vec::new();
            voices.sequence(builder.plan(), now, beats(bpm, gain), &mut ops);
            ops.iter()
                .map(|op| match op {
                    Op::Play { at, .. } => Ok(*at),
                    Op::Dropped(reason) => Err(*reason),
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        let mut voices = Voices::default();
        assert_eq!(turn(&mut voices, 0., 120., 1.), [Ok(0.), Ok(500.)]);
        assert_eq!(
            turn(&mut voices, 1200., 120., 0.5),
            [Ok(1200.), Ok(1500.), Ok(2000.)]
        );
        assert_eq!(
            turn(&mut voices, 60_200., 120., 1.),
            [
                Err("Sequence fell behind its clock"),
                Ok(60_200.),
                Ok(60_500.),
                Ok(61_000.)
            ]
        );
        // Beats 5 to 7 are due before a wake at beat 7.5, which also slows the tempo.
        let mut voices = Voices::default();
        assert_eq!(turn(&mut voices, 0., 300., 1.).len(), 5);
        assert_eq!(turn(&mut voices, 1500., 30., 1.), [Ok(1500.); 3]);
    }

    #[test]
    fn a_step_out_of_reach_is_refused_when_the_count_in_starts() {
        let builder = kicks();
        let mut grouped = step(0., "kick", 1.);
        let Value::Record(fields) = &grouped else {
            unreachable!()
        };
        let mut fields = fields.as_slice().to_vec();
        let panned = Value::record([&fields[..], &[N(1.), N(0.)]].concat());
        fields[3] = Value::str("pad");
        grouped = Value::record(fields);
        for bad in [grouped, panned] {
            let mut voices = Voices::default();
            let mut ops = Vec::new();
            let inputs = [
                Value::list(vec![track(0.25, vec![bad])]),
                N(30.),
                N(-4.),
                Value::list(vec![]),
                Value::str(""),
                Value::str(""),
            ];
            voices.sequence(builder.plan(), 0., Ok(Some(inputs)), &mut ops);
            assert_eq!(ops, [Op::Dropped("Unsupported sequence step")]);
        }
    }

    #[test]
    fn the_end_of_the_session_ends_the_schedule() {
        let builder = kicks();
        let mut voices = Voices::default();
        voices.sequence(builder.plan(), 0., beats(120., 1.), &mut Vec::new());
        assert_eq!(voices.next_sequence_wake(), Some(500.));
        assert_eq!(voices.end(50.).len(), 2);
        assert_eq!(voices.next_sequence_wake(), None);
    }

    #[test]
    fn sound_commands_reach_a_step_that_starts_now() {
        let builder = kicks();
        let mut voices = Voices::default();
        let mut ops = Vec::new();
        voices.sequence(builder.plan(), 0., beats(120., 1.), &mut ops);
        ops.clear();
        voices.apply(builder.plan(), 0., None, "stopSounds", &[], &mut ops);
        assert_eq!(ops, [Op::End { id: 1, at: 0. }]);
    }

    #[test]
    fn a_step_without_a_sound_is_a_rest() {
        let builder = kicks();
        let mut voices = Voices::default();
        let mut ops = Vec::new();
        let steps = vec![step(0., "", 1.), step(0.5, "kick", 1.)];
        let inputs = [
            Value::list(vec![track(4., steps)]),
            N(120.),
            N(0.),
            Value::list(vec![]),
            Value::str(""),
            Value::str(""),
        ];
        voices.sequence(builder.plan(), 0., Ok(Some(inputs)), &mut ops);
        assert!(matches!(ops[..], [Op::Play { at: 250., .. }]), "{ops:?}");
    }

    #[test]
    fn an_undeclared_sound_stops_the_sequence_with_one_report() {
        let builder = kicks();
        let mut voices = Voices::default();
        let mut ops = Vec::new();
        // The step is out of reach of the first fill.
        let inputs = [
            Value::list(vec![track(4., vec![step(3., "snare", 1.)])]),
            N(120.),
            N(-4.),
            Value::list(vec![]),
            Value::str(""),
            Value::str(""),
        ];
        for now in [0., 500., 4000., 6000.] {
            voices.sequence(builder.plan(), now, Ok(Some(inputs.clone())), &mut ops);
        }
        assert_eq!(ops, [Op::Dropped("Undeclared sound")]);
    }

    #[test]
    fn a_refused_edit_at_a_late_wake_has_one_report() {
        let builder = kicks();
        let mut voices = Voices::default();
        voices.sequence(builder.plan(), 0., beats(120., 1.), &mut Vec::new());
        let mut ops = Vec::new();
        let mut inputs = beats(120., 1.).unwrap().unwrap();
        inputs[0] = Value::list(vec![track(1., vec![step(2., "kick", 1.)])]);
        voices.sequence(builder.plan(), 60_000., Ok(Some(inputs)), &mut ops);
        assert_eq!(ops, [Op::Dropped("Unsupported sequence step")]);
    }

    #[test]
    fn an_edit_of_the_first_beat_moves_only_the_count_in() {
        let builder = kicks();
        let input = |from: f64| {
            let intro = (0..-from as usize).map(|beat| step(beat as f64, "kick", 0.5));
            Ok(Some([
                Value::list(vec![track(1., vec![step(0., "kick", 1.)])]),
                N(120.),
                N(from),
                Value::list(intro.collect()),
                Value::str(""),
                Value::str(""),
            ]))
        };
        // The edit is at beat -2.5 or, once the count-in has passed, at beat 0.5.
        for (now, from, expected) in [
            (750., -2., vec![(1000., 0.5), (1500., 0.5)]),
            (750., 0., vec![]),
            (2250., -2., vec![(2500., 1.), (3000., 1.)]),
            (2250., 0., vec![(2500., 1.), (3000., 1.)]),
        ] {
            let mut voices = Voices::default();
            let mut clock = 0.;
            while clock < now {
                voices.sequence(builder.plan(), clock, input(-4.), &mut Vec::new());
                clock = voices.next_sequence_wake().unwrap();
            }
            let mut ops = Vec::new();
            voices.sequence(builder.plan(), now, input(from), &mut ops);
            let starts: Vec<_> = ops
                .iter()
                .filter_map(|op| match op {
                    Op::Play { at, gain, .. } => Some((*at, *gain)),
                    Op::End { .. } => None,
                    other => panic!("{other:?}"),
                })
                .collect();
            assert_eq!(starts, expected, "from {from} at {now}");
        }
    }
}
