//! Tells the app when a motion that `motion("id", then=action)` awaits has ended (LLP 1172.012
//! E13).
use exact_motion::{engine::TransformTrack, transform::TransformList, Engine, Property, Value};

/// Something that a box plays and that ends by itself.
#[derive(Clone, PartialEq)]
pub(crate) enum Track {
    Value(Property, Value),
    List(TransformList),
    Animation(String),
}

/// What the box plays now, without paused, endless and dragged animations.
pub(crate) fn tracks(
    engine: &Engine,
    key: u64,
    slots: &[Property],
    list: Option<&TransformTrack>,
) -> Vec<Track> {
    let slots = slots.iter().filter(|&&slot| engine.is_active(key, slot));
    let values = slots.filter_map(|&slot| Some(Track::Value(slot, engine.target(key, slot)?)));
    let list = list.and_then(TransformTrack::underway).cloned();
    let animations = plays(engine, key).map(|(name, _)| Track::Animation(name.to_owned()));
    values
        .chain(list.map(Track::List))
        .chain(animations)
        .collect()
}

/// The names of the animations that a box still plays, each with its end.
fn plays(engine: &Engine, key: u64) -> impl Iterator<Item = (&str, f64)> {
    let now = engine.sample_time();
    let plays = engine.animation_plays(key).iter();
    let ends = plays
        .filter(|play| play.hold.is_none())
        .map(move |play| (play.animation.name.as_str(), play.end_at(now)));
    ends.filter(move |(_, end)| end.is_finite() && *end > now)
}

/// The end of a motion that an action awaits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ended {
    pub ticket: u32,
    /// False when another change took the motion over or removed the element.
    pub finished: bool,
    /// The revision that the window showed then.
    pub revision: u64,
}

impl Ended {
    pub fn event(self) -> exact_engine_api::Event {
        exact_engine_api::Event::MotionEnd {
            revision: self.revision,
            ticket: self.ticket,
            finished: self.finished,
        }
    }
}

/// What one frame started on one box.
struct Started {
    key: u64,
    /// The revision of that frame, once all of it is in.
    revision: Option<u64>,
    /// The actions that wait. The worker names them once the frame is on the screen, and one
    /// that no action awaits goes with the next frame.
    tickets: Vec<u32>,
    left: Vec<Track>,
    /// A later change took one of the tracks over, or removed the box.
    cut: bool,
}

#[derive(Default)]
pub(crate) struct Ends {
    /// The revision of the last frame.
    revision: u64,
    started: Vec<Started>,
    /// The answers that `report` hands on.
    ended: Vec<Ended>,
}

impl Ends {
    /// The revision of the last frame.
    #[cfg(feature = "motion-ends")]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A change of the box ended or started tracks.
    pub fn change(&mut self, key: u64, before: Vec<Track>, after: Vec<Track>) {
        for started in self.started.iter_mut().filter(|s| s.key == key) {
            started.cut |= started.left.iter().any(|track| !after.contains(track));
        }
        let mut left = after;
        for track in before {
            if let Some(at) = left.iter().position(|t| *t == track) {
                left.remove(at);
            }
        }
        if !left.is_empty() {
            self.started.push(Started {
                key,
                revision: None,
                tickets: Vec::new(),
                left,
                cut: false,
            });
        }
    }

    /// Forget the tracks that ended by themselves. `playing` gives those that a box still plays.
    #[cfg(feature = "motion-ends")]
    pub fn retire(&mut self, playing: impl Fn(u64) -> Vec<Track>) {
        for started in self.started.iter_mut().filter(|s| !s.left.is_empty()) {
            let playing = playing(started.key);
            started.left.retain(|track| playing.contains(track));
        }
    }

    /// Every motion under way ends now.
    #[cfg(feature = "motion-ends")]
    pub fn finish(&mut self) {
        self.started.iter_mut().for_each(|s| s.left.clear());
    }

    /// Whether [`Self::report`] has an answer without more time.
    #[cfg(feature = "motion-ends")]
    pub fn over(&self) -> bool {
        let mut started = self.started.iter();
        let over = |s: &Started| !s.tickets.is_empty() && (s.cut || s.left.is_empty());
        !self.ended.is_empty() || started.any(over)
    }

    /// The box is gone.
    pub fn cut(&mut self, key: u64) {
        let gone = self.started.iter_mut().filter(|s| s.key == key);
        gone.for_each(|started| started.cut = true);
    }

    /// Every change of the frame is in.
    pub fn commit(&mut self, revision: u64) {
        self.revision = revision;
        self.started.retain_mut(|s| {
            let new = s.revision.is_none();
            s.revision.get_or_insert(revision);
            new || !s.tickets.is_empty()
        });
    }

    /// Wait for what the last frame started on these elements.
    pub fn follow(&mut self, motions: Vec<(u32, u32)>) {
        let last = Some(self.revision);
        for (ticket, node) in motions {
            let mut started = self.started.iter_mut();
            match started.find(|s| s.key as u32 == node && s.revision == last) {
                Some(started) => started.tickets.push(ticket),
                None => self.answer(ticket, true),
            }
        }
    }

    fn answer(&mut self, ticket: u32, finished: bool) {
        self.ended.push(Ended {
            ticket,
            finished,
            revision: self.revision,
        });
    }

    /// The answer for each motion that is over. `playing` gives the tracks of a box.
    pub fn report(&mut self, playing: impl Fn(u64) -> Vec<Track>) -> Vec<Ended> {
        let mut started = std::mem::take(&mut self.started);
        // What starts between two frames belongs to no update, so no action awaits it.
        started.retain(|s| s.revision.is_some());
        started.retain_mut(|s| {
            if !s.cut && !s.left.is_empty() {
                let playing = playing(s.key);
                s.left.retain(|track| playing.contains(track));
            }
            let over = s.cut || s.left.is_empty();
            if !over || s.tickets.is_empty() {
                // The worker can still name an action for a short motion that is over.
                return true;
            }
            for ticket in s.tickets.drain(..) {
                self.answer(ticket, !s.cut);
            }
            false
        });
        self.started = started;
        std::mem::take(&mut self.ended)
    }

    #[cfg(all(target_os = "linux", feature = "desktop"))]
    pub fn waits(&self) -> bool {
        self.started.iter().any(|s| !s.left.is_empty())
    }

    /// When an animation ends. It can end after its last visible change.
    pub fn next(&self, engine: &Engine) -> Option<f64> {
        let waits = self.started.iter().filter(|s| !s.left.is_empty());
        let ends = waits.flat_map(|s| plays(engine, s.key)).map(|(_, end)| end);
        ends.reduce(f64::min)
    }
}
