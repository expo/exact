//! A session with no device runs its sequence, publishes its position and, in an authored
//! test, records each hit (LLP 1125 D5).
use super::*;
use crate::refusal::Reason;
use crate::sounds::{Notes, Op, Voices, STALLED};
use exact_core_plan::host_facts::Transport;

/// The most hits that one test records.
const HITS: usize = 65536;

/// How often one turn can move the sequence through what its position mounts.
const ROUNDS: usize = 16;

#[derive(Clone, Default)]
pub(super) struct Recorder {
    voices: Voices,
    history: Vec<Hit>,
    /// The app plays on when it is hidden.
    background_audio: bool,
}

impl Recorder {
    pub(super) fn new(manifest: &Json) -> Self {
        let session = manifest["audio_session"].as_str();
        let modes = manifest["host"]["ios"]["backgroundModes"].as_array();
        Self {
            background_audio: matches!(session, Some("playback" | "playback-mix"))
                && modes.is_some_and(|modes| modes.iter().any(|mode| mode == "audio")),
            ..Self::default()
        }
    }

    /// Forgets a session that has closed.
    pub(super) fn clear(&mut self) {
        self.voices = Voices::default();
        self.history.clear();
    }
}

/// One sound as an authored test sees it. Times are in ms of the session's clock.
#[derive(Clone)]
pub struct Hit {
    id: u64,
    pub src: String,
    pub at: f64,
    pub gain: f64,
    pub ends: f64,
    pub rate: f64,
    pub pan: f64,
    /// Why it ends, in the words of `expect sound … by`.
    pub by: &'static str,
    pub impact: Option<&'static str>,
}

impl Hit {
    fn end(&mut self, at: f64, notes: &Notes) {
        // It ran out before this could end it.
        if at >= self.ends {
            return;
        }
        let waiting = self.at >= at;
        self.by = if notes.edited.contains(&self.id) {
            "edit"
        } else if notes.cut.contains(&(self.id, at)) {
            ["group", "cut"][usize::from(waiting)]
        } else {
            ["stop", "cancelled"][usize::from(waiting)]
        };
        self.ends = at.max(self.at);
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The sounds of an authored test whose app declares a sequence, in the order issued.
    pub fn sequence_hits(&self) -> Option<&[Hit]> {
        Some(&self.inspect.dev.as_ref()?.transport.as_ref()?.history)
    }

    /// The next instant in `(now, until)` at which the sequence needs a turn.
    pub(crate) fn sequence_wake(&self, now: f64, until: f64) -> Option<f64> {
        self.inspect.dev.as_ref()?.transport.as_ref()?;
        let at = self.timing.arm.sequence_at?;
        (now < at && at < until).then_some(at)
    }

    pub(crate) fn record_sequence(
        &mut self,
        mut verdict: Verdict,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        if verdict != Verdict::Accepted || self.session.is_none() {
            return verdict;
        }
        let Some(dev) = self.inspect.dev.as_mut() else {
            return verdict;
        };
        let Some(mut recorder) = dev.transport.take() else {
            return verdict;
        };
        let authored = dev.authored;
        let mut refusal = None;
        for round in 0.. {
            match self.capture_sequence(&mut recorder, authored, &mut refusal) {
                Ok(false) => break,
                // The new position can mount what this turn has yet to present, and a handler
                // that runs then can move the sequence again.
                Ok(true) if round < ROUNDS => verdict = self.present_authored(verdict, writes),
                Ok(true) => {
                    refusal.get_or_insert("a sequence and what reads its position did not settle");
                }
                Err(reason) => {
                    refusal.get_or_insert(reason);
                }
            }
            if refusal.is_some() || verdict != Verdict::Accepted {
                break;
            }
        }
        self.inspect.dev.as_mut().unwrap().transport = Some(recorder);
        let Some(reason) = refusal else {
            return verdict;
        };
        let reason = Reason::Named(reason);
        self.log.refused.push((self.recorded(), reason));
        Verdict::AppRefused
    }

    /// Whether the position changed. `refusal` takes the first thing that the turn asked and the
    /// session cannot do. The turn has committed by then, so its position is published all the
    /// same.
    fn capture_sequence(
        &mut self,
        recorder: &mut Recorder,
        authored: bool,
        refusal: &mut Option<&'static str>,
    ) -> Result<bool, &'static str> {
        let session = self.session.as_mut().unwrap();
        let refused =
            session.drain_matching_commands(|name| matches!(name, "share" | "requestMIDIAccess"));
        if !refused.is_empty() {
            *refusal = Some("share and requestMIDIAccess need a device; run them on one");
        }
        let now = session.now();
        let facts = self.host.facts.as_ref();
        let hidden = !recorder.background_audio
            && facts.is_some_and(|f| f.window_page.is_some_and(|page| page.hidden));
        recorder.voices.set_sequence_hidden(hidden);
        recorder.voices.notes = Some(Notes::default());
        let ops = self.take_sounds(&mut recorder.voices);
        for op in ops {
            match op {
                // Nobody hears a preview, and one jump of its clock can pass issued sounds.
                Op::Dropped(STALLED) if !authored => {}
                Op::Dropped(reason) => {
                    refusal.get_or_insert(reason);
                }
                Op::Set { .. } => {
                    refusal.get_or_insert(
                        "setSounds needs a device; a silent session keeps no levels",
                    );
                }
                Op::Play { .. } | Op::End { .. } if !authored => {}
                Op::Play {
                    id,
                    src,
                    at,
                    gain,
                    rate,
                    pan,
                    looped,
                    ambient: _,
                } => {
                    if recorder.history.len() == HITS {
                        refusal.get_or_insert("a test records at most 65536 sounds; split it");
                        continue;
                    }
                    let mut files = self.plan.sounds.iter();
                    let file = files.find(|r| self.plan.str(r.src) == src).unwrap();
                    let length = 1000. * file.frames as f64 / file.rate as f64 / rate;
                    let notes = recorder.voices.notes.as_ref().unwrap();
                    let impact = notes.impacts.iter().find(|(of, _)| *of == id);
                    recorder.history.push(Hit {
                        impact: impact.map(|(_, kind)| *kind),
                        id,
                        src,
                        at,
                        gain,
                        rate,
                        pan,
                        ends: if looped { f64::INFINITY } else { at + length },
                        by: "end",
                    });
                }
                Op::End { id, at } => {
                    let notes = recorder.voices.notes.as_ref().unwrap();
                    if let Some(hit) = recorder.history.iter_mut().rev().find(|h| h.id == id) {
                        hit.end(at, notes);
                    }
                }
            }
        }
        let before = self
            .host
            .facts
            .as_ref()
            .and_then(|f| f.transport.as_deref());
        let position = match recorder.voices.position(now) {
            Some(position) => {
                if position.counting {
                    let end = recorder.voices.count_in_end();
                    let wake = &mut self.timing.arm.sequence_at;
                    *wake = wake.zip(end).map(|(refill, end)| refill.min(end));
                }
                Some(position)
            }
            None => before.map(|last| Transport {
                playing: false,
                counting: false,
                background: last.background || last.playing && hidden,
                ..last.clone()
            }),
        };
        if position.as_ref() == before {
            return Ok(false);
        }
        self.try_update_host_facts(|facts| {
            facts.transport = position.map(Box::new);
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
