//! What the uniform renderer needs of the player, whose widgets only have the place of what they show.
use super::*;
use uniform::{Look as Shown, Other};

impl Motion {
    /// Whether the box is elsewhere than in its place, plays keyframes, or fades or hides by itself.
    pub fn moves(&self, opacity: f32) -> bool {
        self.list.is_some()
            || self.visible.is_some()
            || [&self.animations, &self.exit]
                .iter()
                .any(|list| !list.0.is_empty())
            || self.degrees != 0.
            || [self.translate, self.scale] != [Value::ZERO, Value::new(1., 1.)]
            || opacity < 1. && self.passes(Slot::Opacity)
    }

    /// Whether the background and the color of the text can change over time.
    pub fn tints(&self) -> [bool; 2] {
        [Slot::BackgroundColor, Slot::Color].map(|slot| {
            let mut lists = [&self.animations, &self.exit].into_iter();
            self.passes(slot) || lists.any(|list| list.properties().contains(&slot))
        })
    }

    fn passes(&self, slot: Slot) -> bool {
        (self.transitions.0.iter()).any(|row| row.property.covers(slot))
    }
}

impl Player {
    /// The colors that boxes have in place of their own. An opacity there covers what a state gives a
    /// box, as the style sheet does while the player fades it.
    pub(super) fn played(&self) -> Vec<Shown> {
        let state = self.state.borrow();
        let drawn = state.boxes.iter().filter(|(_, m)| m.drawn);
        let played = drawn.flat_map(|(key, m)| {
            let [opacity, .., fill, ink] = m.shown;
            let rest = colour(m.paint.background_light).to_rgba8();
            let faded = m.styled[0].is_some_and(|rest| rest != opacity);
            let [fill, ink] = [fill, ink].map(Value::to_rgba8);
            let inked = m.ink.is_some_and(|rest| rest.to_rgba8() != ink);
            let both = |colour| [u32::from_be_bytes(colour); 2];
            let others = [
                (rest != fill).then_some(Other::Background(both(fill))),
                inked.then_some(Other::Ink(both(ink))),
                faded.then_some(Other::Opacity(1.)),
            ];
            let node = *key as u32;
            let look = move |other| Shown::played(node, other);
            others.into_iter().flatten().map(look)
        });
        let mut played: Vec<_> = played.collect();
        played.sort_by_key(|look| look.node);
        played
    }
}
