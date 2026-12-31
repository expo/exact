//! An element that comes back while its exit plays goes on from what it shows (LLP 1063 D4).

use super::{AnimationPlay, Engine};
use crate::animation::{Animation, Animations, Direction, FillMode, Keyframe, Keyframes};
use crate::easing::{Easing, StepPosition};
use crate::property::{Property, Value};
use exact_svg_parse::TransformList;

/// What an interrupted exit has made of a play of the element that came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Turn {
    /// Nothing. The play is as its row has it.
    No,
    /// An entrance that starts at what the exit showed, or that a later exit starts from.
    Entrance,
    /// Beside the row: a value on its way back.
    Track,
}

/// A property that keyframes set. `None` is the `transform` list.
type Set = Option<Property>;

/// What the leaving element shows of one property.
enum Shown {
    Value(Property, Value),
    List(TransformList),
}

impl Shown {
    fn set(&self) -> Set {
        match self {
            Shown::Value(property, _) => Some(*property),
            Shown::List(_) => None,
        }
    }

    fn put(&self, frame: &mut Keyframe) {
        match self {
            Shown::Value(property, value) => {
                clear(frame, Some(*property));
                frame.values.push((*property, *value));
            }
            Shown::List(list) => frame.transform = Some(list.clone()),
        }
    }
}

fn sets(frame: &Keyframe, set: Set) -> bool {
    match set {
        Some(property) => frame.values.iter().any(|(p, _)| *p == property),
        None => frame.transform.is_some(),
    }
}

fn clear(frame: &mut Keyframe, set: Set) {
    match set {
        Some(property) => {
            frame.values.retain(|(p, _)| *p != property);
            frame.dark.retain(|(p, _)| *p != property);
        }
        None => frame.transform = None,
    }
}

fn first(easing: Option<Easing>) -> Keyframe {
    Keyframe {
        offset: 0.,
        easing,
        values: Vec::new(),
        dark: Vec::new(),
        transform: None,
    }
}

fn animates(animation: &Animation, set: Set) -> bool {
    animation.keyframes.0.iter().any(|frame| sets(frame, set))
}

/// The keyframe that gives a property its value at 0%.
fn opening(animation: &Animation, set: Set) -> Option<&Keyframe> {
    let frames = animation.keyframes.0.iter();
    frames
        .take_while(|f| f.offset == 0.)
        .filter(|f| sets(f, set))
        .last()
}

/// Start these keyframes at what the exit showed, with the easing they had.
fn start_at(animation: &mut Animation, shown: &Shown) {
    let set = shown.set();
    let easing = opening(animation, set).and_then(|f| f.easing.clone());
    let mut frames = animation.keyframes.0.to_vec();
    let start = frames.iter_mut().take_while(|f| f.offset == 0.);
    start.for_each(|frame| clear(frame, set));
    match frames.first_mut() {
        Some(frame) if frame.offset == 0. && frame.easing == easing => shown.put(frame),
        _ => {
            let mut frame = first(easing);
            shown.put(&mut frame);
            frames.insert(0, frame);
        }
    }
    animation.keyframes = Keyframes(frames.into());
}

/// A track from what the exit showed to the element's own value.
fn track(shown: &Shown, duration: f64, easing: Easing) -> Animation {
    let mut frame = first(None);
    shown.put(&mut frame);
    Animation {
        duration,
        easing,
        keyframes: Keyframes([frame].into()),
        ..Default::default()
    }
}

/// The value of the last play that applies. An exit starts from what the entrance or the return
/// that it interrupts showed, and any other play from `own`.
pub(super) fn topmost<V>(
    plays: &[AnimationPlay],
    own: &V,
    sample: &impl Fn(&AnimationPlay, &V) -> Option<V>,
) -> Option<V> {
    plays.iter().enumerate().rev().find_map(|(i, play)| {
        let below = &plays[..i];
        let below = below.iter().any(|p| p.turn != Turn::No).then_some(below);
        let shown = below.and_then(|below| topmost(below, own, sample));
        sample(play, shown.as_ref().unwrap_or(own))
    })
}

impl AnimationPlay {
    fn beside(animation: Animation, now: f64, pending: Option<f64>, dark: bool) -> Self {
        Self {
            animation,
            start: now,
            hold: None,
            dark,
            pending,
            clock_wait: false,
            at_end: false,
            turn: Turn::Track,
        }
    }

    /// The time before it first shows, counted from now.
    fn wait(&self) -> f64 {
        match self.animation.fill {
            FillMode::Backwards | FillMode::Both => 0.,
            _ => self.animation.delay.max(0.),
        }
    }
}

impl Engine {
    /// Bring an element back as `node` while `leaving` plays its exit, its last `count` plays.
    /// `list` is the `transform` list that `leaving` shows, if it has one. Call it once `node`
    /// has its values and its `animation` row, and before removing `leaving`.
    ///
    /// The entrance that shows first starts at what `leaving` shows, if it plays once forwards.
    /// Every other property of the exit goes back to the value of `node` with the exit's easing,
    /// in the time that the exit has played, up to one iteration. That includes what was left of
    /// an earlier return.
    pub fn turn_exit(
        &mut self,
        leaving: u64,
        count: usize,
        node: u64,
        list: Option<&TransformList>,
    ) {
        let now = self.sample_time();
        let left = self.animations.get(&leaving).map_or(&[][..], Vec::as_slice);
        if self.still || left.is_empty() {
            return;
        }
        let (before, exits) = left.split_at(left.len().saturating_sub(count));
        let mut mask = exits.iter().fold(0, |mask, play| {
            mask | play.animation.keyframes.property_mask()
        });
        let mut shown = Vec::new();
        while mask != 0 {
            let property = Property::from_slot(mask.trailing_zeros());
            mask &= mask - 1;
            let value = self.sampled_value(leaving, property);
            shown.extend(value.map(|value| Shown::Value(property, value)));
        }
        let listed = exits.iter().any(|play| animates(&play.animation, None));
        shown.extend(list.filter(|_| listed).cloned().map(Shown::List));

        let timed = self.timeline_bound(node);
        let mut plays = self.animations.get(&node).cloned().unwrap_or_default();
        let entrances = plays.len();
        let pending = self.start_on_frame.then_some(now);
        let dark = plays.first().is_some_and(|play| play.dark);
        for shown in shown {
            let set = shown.set();
            let entrance = plays[..entrances]
                .iter_mut()
                .filter(|play| animates(&play.animation, set))
                .rev()
                .min_by(|a, b| a.wait().total_cmp(&b.wait()));
            if let Some(play) = entrance {
                let row = &play.animation;
                let once = row.direction == Direction::Normal && row.iterations == 1.;
                // A session clock or a drag can have it partway already.
                if once && !row.paused && !timed && play.local(now) == 0. {
                    start_at(&mut play.animation, &shown);
                    play.turn = Turn::Entrance;
                    let wait = play.wait();
                    if wait > 0. {
                        let held = Easing::Steps {
                            count: 1,
                            position: StepPosition::JumpEnd,
                        };
                        let held = track(&shown, wait, held);
                        plays.push(AnimationPlay::beside(held, now, pending, dark));
                    }
                }
                continue;
            }
            let play = exits.iter().rev().find(|p| animates(&p.animation, set));
            let Some(play) = play else { continue };
            let row = &play.animation;
            let opening = opening(row, set);
            // A delay counts while the exit holds a first keyframe of its own.
            let held =
                opening.is_some() && matches!(row.fill, FillMode::Backwards | FillMode::Both);
            let begun = if held { row.delay.min(0.) } else { row.delay };
            let remains = before
                .iter()
                .filter(|play| play.turn == Turn::Track && animates(&play.animation, set))
                .map(|play| play.animation.duration - play.local(now))
                .fold(0., f64::max);
            let duration = ((play.local(now) - begun).max(0.) + remains).min(row.duration);
            if duration > 0. {
                let easing = opening.and_then(|f| f.easing.as_ref());
                let back = track(&shown, duration, easing.unwrap_or(&row.easing).clone());
                plays.push(AnimationPlay::beside(back, now, pending, dark));
            }
        }
        if plays.is_empty() {
            return;
        }
        self.dirty_mask(node, super::animate::plays_mask(&plays, false));
        self.animations.insert(node, plays);
        self.schedule_animations(node);
    }

    /// An exit that begins during an entrance, or on the way back, goes on from there. An endless
    /// animation plays on below it.
    pub(super) fn hold_shown(plays: &mut [AnimationPlay], exit: &Animations, now: f64) {
        for play in plays {
            let row = &play.animation;
            let mask = row.keyframes.property_mask();
            let meets = exit.0.iter().any(|exit| {
                exit.keyframes.property_mask() & mask != 0
                    || animates(exit, None) && animates(row, None)
            });
            if play.turn == Turn::No {
                if !meets || !row.end_time().is_finite() {
                    continue;
                }
                play.turn = Turn::Entrance;
            }
            play.hold
                .get_or_insert(play.pending.unwrap_or(now) - play.start);
            play.pending = None;
        }
    }

    /// Take a new `animation` row and keep what an exit has turned around: a restated row
    /// neither restarts an entrance at its own first keyframe nor drops a value on its way.
    pub(super) fn keep_turned(
        &mut self,
        node: u64,
        animations: &Animations,
        install: impl FnOnce(&mut Self, &Animations),
    ) {
        let turned = |plays: &Vec<AnimationPlay>| plays.iter().any(|p| p.turn != Turn::No);
        if !self.animations.get(&node).is_some_and(turned) {
            return install(self, animations);
        }
        let (now, still) = (self.sample_time(), self.still);
        let plays = self.animations.get_mut(&node).expect("a turned play");
        let mut tracks: Vec<_> = plays.extract_if(.., |p| p.turn == Turn::Track).collect();
        let mut row = animations.clone();
        // As the row is paired: from its end, each name with the last play of that name.
        let mut unpaired: Vec<_> = plays.iter().filter(|_| !still).collect();
        for entry in row.0.iter_mut().rev() {
            let paired = unpaired
                .iter()
                .rposition(|p| p.animation.name == entry.name);
            let play = paired.map(|at| unpaired.remove(at));
            if let Some(play) = play.filter(|p| p.turn == Turn::Entrance) {
                entry.keyframes = play.animation.keyframes.clone();
            }
        }
        if still {
            plays.iter_mut().for_each(|p| p.turn = Turn::No);
        }
        let gone = |play: &mut AnimationPlay| still || play.local(now) >= play.animation.duration;
        let gone: Vec<_> = tracks.extract_if(.., gone).collect();
        self.dirty_mask(node, super::animate::plays_mask(&gone, false));
        install(self, &row);
        if !tracks.is_empty() {
            self.animations.entry(node).or_default().extend(tracks);
            self.schedule_animations(node);
        }
    }
}
