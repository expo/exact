//! Joint rotations a game sets over playback (LLP 1183.007 L5).
use exact_game_core::{components, math::Quat};
use std::borrow::Cow;

/// One named joint's rotation, laid over what the clips give it.
#[derive(Clone, Debug, PartialEq)]
pub struct JointTurn {
    /// The node's name in the model file.
    pub joint: Cow<'static, str>,
    pub rotation: Quat,
    /// How much of the turn is applied, in 0..=1.
    pub weight: f32,
    /// Whether `rotation` stands in for the clips' instead of following it.
    pub replaces: bool,
}

impl JointTurn {
    /// Turns the joint further from where the clips leave it, about its own axes.
    pub fn add(joint: impl Into<Cow<'static, str>>, rotation: Quat) -> Self {
        Self {
            joint: joint.into(),
            rotation,
            weight: 1.0,
            replaces: false,
        }
    }
    /// Sets the joint's rotation relative to its parent, whatever the clips give.
    pub fn replace(joint: impl Into<Cow<'static, str>>, rotation: Quat) -> Self {
        Self {
            replaces: true,
            ..Self::add(joint, rotation)
        }
    }
    /// Mixes from the clips' rotation at 0 to the whole turn at 1.
    pub fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }
}

/// An animated model's joint turns, applied in order beside [`crate::Animate`] or
/// over the rest pose without it. [`crate::Solids::turned_models`] and
/// [`crate::Solids::turned_socket_models`] draw them.
///
/// A frame between two ticks mixes their poses, counting a joint named at only
/// one of them as unturned at the other. Adding or removing the look itself is a
/// cut: keep an empty one to ease in from the clips.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JointTurns(pub Vec<JointTurn>);

impl<const N: usize> From<[JointTurn; N]> for JointTurns {
    fn from(turns: [JointTurn; N]) -> Self {
        Self(turns.into())
    }
}
components! { looks: [JointTurns] }
