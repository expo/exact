//! Rows of the world table that an app's `Surface` draws (LLP 1009).
use crate::{AppleDeviceEvent, Sides, WorldSession};
use exact_game_core::PointerPhase;
use exact_game_host::{Made, Refusal};
use exact_game_surface::HostEvent;
pub use exact_gpu_surface::Surface;
use exact_gpu_surface::{Input, Key, Phase, Pointer};

impl HostEvent for AppleDeviceEvent {
    fn input(&self) -> Option<Input<'_>> {
        match self {
            Self::Pointer { phase, at } => Some(Input::Pointer(Pointer {
                phase: match phase {
                    PointerPhase::Down => Phase::Down,
                    PointerPhase::Move => Phase::Move,
                    PointerPhase::Up => Phase::Up,
                    PointerPhase::Cancel => Phase::Cancel,
                },
                at: at.map(|v| v as f32),
            })),
            Self::Action { name, down } => Some(Input::Key(Key {
                code: name,
                down: *down,
            })),
            _ => None,
        }
    }
}

/// What a row's [`WorldMake`](crate::WorldMake) runs for the surface that `app.json` calls
/// `name`. It keeps nothing.
pub fn make<S: Surface + 'static>(
    name: &'static str,
    sides: Sides,
) -> Result<Made<AppleDeviceEvent>, Refusal> {
    exact_game_surface::make::<S, _>(name, sides.shaders, sides.draw, sides.link)
}

impl WorldSession {
    /// Passes the arguments that the `canvas` has now, as [`exact_gpu_surface::Args::read`]
    /// takes them. The surface hears them once, before its next draw, if one differs.
    pub fn set_args(&self, args: &[u8]) {
        if self.link.set_args(args) {
            self.draw.request_draw();
        }
    }
    /// The oldest message that the surface sent and no call has taken.
    pub fn take_message(&self) -> Option<String> {
        self.link.take_message()
    }
}
