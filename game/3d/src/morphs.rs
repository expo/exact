//! Morph target weights a game sets over playback (LLP 1183.007 L5).
use exact_game_core::components;
use std::borrow::Cow;

/// Weights of an animated model's morph targets by the targets' names in the
/// model file, beside [`crate::Animate`] or without it. 0 leaves the target out
/// and 1 applies it whole; a value outside them goes further than the target.
/// [`crate::Solids::morphed_models`] and [`crate::Solids::morphed_socket_models`]
/// draw them.
///
/// A name sets that target on every mesh of the model that has it, in place of
/// what the clips give it. A target not named follows the clips, or keeps the
/// file's default. The last of two weights for one name counts.
///
/// A frame between two ticks mixes their weights. Adding or removing the look
/// itself is a cut: keep an empty one to ease in from the clips.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MorphWeights(pub Vec<(Cow<'static, str>, f32)>);

impl<N: Into<Cow<'static, str>>> FromIterator<(N, f32)> for MorphWeights {
    fn from_iter<I: IntoIterator<Item = (N, f32)>>(weights: I) -> Self {
        Self(weights.into_iter().map(|(n, w)| (n.into(), w)).collect())
    }
}
impl<N: Into<Cow<'static, str>>, const COUNT: usize> From<[(N, f32); COUNT]> for MorphWeights {
    fn from(weights: [(N, f32); COUNT]) -> Self {
        weights.into_iter().collect()
    }
}
components! { looks: [MorphWeights] }
