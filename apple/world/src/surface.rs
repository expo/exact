//! Rows of the world table that an app's `Surface` draws (LLP 1009).
use crate::{AppleDeviceEvent, Sides, WorldSession};
use exact_game_host::{Made, Refusal};
use exact_game_mount::Posted;
pub use exact_game_os_text::Face;
use exact_game_surface::HostEvent;
pub use exact_gpu_surface::Surface;
use exact_gpu_surface::{Glyphs, Input, Key, Phase, Pointer};

/// The places of the queue that moves leave free, for the presses and keys that must end.
const KEPT: usize = 16;

impl HostEvent for AppleDeviceEvent {
    fn input(&self) -> Option<Input<'_>> {
        match self {
            Self::Surface(pointer) => Some(Input::Pointer(*pointer)),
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
    let fonts = sides.fonts;
    let glyphs = move || glyphs(fonts);
    exact_game_surface::make::<S, _>(name, sides.shaders, sides.draw, sides.link, glyphs)
}
#[cfg(target_vendor = "apple")]
fn glyphs(fonts: &'static [Face]) -> Box<dyn Glyphs> {
    Box::new(exact_game_os_text::SystemGlyphs::new(fonts))
}
/// A test on another system has no Core Text.
#[cfg(not(target_vendor = "apple"))]
fn glyphs(_fonts: &'static [Face]) -> Box<dyn Glyphs> {
    Box::new(exact_gpu_surface::Boxes)
}

impl WorldSession {
    /// Passes the arguments that the `canvas` has now, as [`exact_gpu_surface::Args::read`]
    /// takes them. The surface hears them once, before its next draw, if one differs.
    pub fn set_args(&self, args: &[u8]) {
        if self.link.set_args(args) {
            self.draw.request_draw();
        }
    }
    /// Passes a finger or the mouse. Answers whether the surface will hear it: a move gives way
    /// when little room is left, and a hover always finds room.
    pub fn point(&self, pointer: Pointer, timestamp_s: f64) -> bool {
        if matches!(pointer.phase, Phase::Hover | Phase::Leave) {
            self.gesture(Input::Pointer(pointer));
            return true;
        }
        let at = self.clocks.event_time(timestamp_s);
        let event = AppleDeviceEvent::Surface(pointer);
        let mut handle = self.handle();
        let room = pointer.phase != Phase::Move || handle.room() > KEPT;
        room && handle.input(Posted::Device { at, event }).is_ok()
    }
    /// Adds a hover, a wheel or a pinch step to those that the next frame takes.
    pub fn gesture(&self, step: Input<'_>) {
        self.link.step(step);
        self.draw.request_draw();
    }
    /// The text that the surface described last, if it is a new one.
    pub fn take_description(&self) -> Option<String> {
        self.link.take_description()
    }
    /// The oldest message that the surface sent and no call has taken.
    pub fn take_message(&self) -> Option<String> {
        self.link.take_message()
    }
}
