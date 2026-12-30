//! What `expect sound` reads: every sound the app has started or scheduled, and how each ends.
use super::*;

#[derive(Default)]
pub struct Heard {
    voices: Voices,
    /// In the order of their ids, which count from 1.
    sounds: Vec<Sound>,
}

pub struct Sound {
    pub src: String,
    pub at: f64,
    /// The gain, rate and pan last set. A glide may still be on its way there.
    pub gain: f64,
    pub rate: f64,
    pub pan: f64,
    /// When and how it ends as things stand. `None` for a loop that nothing has ended.
    pub end: Option<(f64, &'static str)>,
}

impl Heard {
    pub fn sounds(&self) -> &[Sound] {
        &self.sounds
    }
}

fn record(sounds: &mut Vec<Sound>, command: &str, ops: &[Op]) {
    for op in ops {
        match op {
            Op::Play {
                src,
                at,
                gain,
                rate,
                pan,
                ..
            } => sounds.push(Sound {
                src: src.clone(),
                at: *at,
                gain: *gain,
                rate: *rate,
                pan: *pan,
                end: None,
            }),
            Op::Set {
                id,
                gain,
                rate,
                pan,
                ..
            } => {
                let sound = &mut sounds[*id as usize - 1];
                sound.gain = gain.unwrap_or(sound.gain);
                sound.rate = rate.unwrap_or(sound.rate);
                sound.pan = pan.unwrap_or(sound.pan);
            }
            Op::End { id, at } => {
                let sound = &mut sounds[*id as usize - 1];
                let by = match command {
                    "playSound" | "playSounds" if *at > sound.at => "group",
                    "playSound" | "playSounds" => "cut",
                    _ if *at >= sound.at => "stop",
                    _ => "cancelled",
                };
                sound.end = Some((*at, by));
            }
            Op::Dropped(_) => {}
        }
    }
}

impl Voice {
    /// When the rest of the clip has played at the rates set.
    fn runs_out(&self) -> f64 {
        let glide = self.ramp * (self.from + self.rate) / 2.;
        if self.left >= glide {
            return self.anchor + self.ramp + (self.left - glide) / self.rate;
        }
        let slope = (self.rate - self.from) / self.ramp;
        let root = (self.from * self.from + 2. * slope * self.left).sqrt();
        self.anchor + 2. * self.left / (self.from + root)
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// [`CoreEngine::take_sounds`] for a test, which has no player and runs no sequence.
    pub fn hear_sounds(&mut self, heard: &mut Heard) {
        let Heard { voices, sounds } = heard;
        let mut done = 0;
        self.apply_sounds(voices, &mut Vec::new(), |command, ops| {
            record(sounds, command, &ops[done..]);
            done = ops.len();
        });
        for voice in &voices.voices {
            let out = voice.runs_out();
            let by = if out <= voice.cut { "end" } else { "group" };
            let at = out.min(voice.cut);
            sounds[voice.id as usize - 1].end = at.is_finite().then_some((at, by));
        }
    }
}
