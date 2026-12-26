use crate::steps::Steps;
use crate::{Glyphs, Input, Refusal};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most messages that wait for the app at once.
pub const MAX_MESSAGES: usize = 64;
/// The most bytes that they hold together.
pub const MAX_MESSAGE_BYTES: usize = 65_536;

/// The app has not taken the messages before this one, and there is no room for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;
impl std::fmt::Display for Full {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "At most {MAX_MESSAGES} messages and {MAX_MESSAGE_BYTES} bytes wait for the app. Send this one later."
        )
    }
}
impl std::error::Error for Full {}
impl From<Full> for Refusal {
    fn from(full: Full) -> Self {
        full.to_string().into()
    }
}

/// What a mount's host and its frame thread pass each other. Neither waits for the other.
#[doc(hidden)]
#[derive(Clone)]
pub struct Link {
    passed: Arc<Mutex<Passed>>,
    /// Tells the host that a message waits.
    tell: Arc<dyn Fn() + Send + Sync>,
    /// Opens the host's text system.
    glyphs: Option<fn() -> Box<dyn Glyphs>>,
}
#[derive(Default)]
struct Passed {
    /// The newest arguments, as [`Args::read`](crate::Args::read) takes them.
    args: Option<Vec<u8>>,
    /// Whether the frame thread has yet to take them.
    fresh: bool,
    messages: VecDeque<String>,
    bytes: usize,
    steps: Steps,
    described: Option<String>,
}
impl Link {
    pub fn new(tell: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self {
            passed: Arc::default(),
            tell,
            glyphs: None,
        }
    }
    /// Gives the surface the host's text system, for [`Cx::glyphs`](crate::Cx::glyphs).
    pub fn with_glyphs(self, open: fn() -> Box<dyn Glyphs>) -> Self {
        let glyphs = Some(open);
        Self { glyphs, ..self }
    }
    pub(crate) fn glyphs(&self) -> Option<Box<dyn Glyphs>> {
        self.glyphs.map(|open| open())
    }
    fn passed(&self) -> MutexGuard<'_, Passed> {
        self.passed.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Keeps the newest arguments, and answers whether they differ from the ones before.
    pub fn set_args(&self, args: &[u8]) -> bool {
        let mut passed = self.passed();
        let differ = passed.args.as_deref() != Some(args);
        if differ {
            passed.args = Some(args.into());
            passed.fresh = true;
        }
        differ
    }
    /// The arguments that came since the last call.
    pub fn take_args(&self) -> Option<Vec<u8>> {
        let mut passed = self.passed();
        std::mem::take(&mut passed.fresh).then(|| passed.args.clone())?
    }
    /// Adds a hover, a wheel or a pinch step to those that wait. It takes no place in the
    /// mount's queue.
    pub fn step(&self, step: Input<'_>) {
        self.passed().steps.add(step);
    }
    pub fn take_steps(&self) -> Vec<Input<'static>> {
        self.passed().steps.take()
    }
    pub(crate) fn describe(&self, text: String) {
        self.passed().described = Some(text);
        (self.tell)();
    }
    /// The text that the surface described last, if it is a new one.
    pub fn take_description(&self) -> Option<String> {
        self.passed().described.take()
    }
    pub(crate) fn send(&self, text: String) -> Result<(), Full> {
        let mut passed = self.passed();
        let bytes = passed.bytes + text.len();
        if passed.messages.len() == MAX_MESSAGES || bytes > MAX_MESSAGE_BYTES {
            return Err(Full);
        }
        passed.bytes = bytes;
        passed.messages.push_back(text);
        drop(passed);
        (self.tell)();
        Ok(())
    }
    pub fn has_message(&self) -> bool {
        !self.passed().messages.is_empty()
    }
    /// The oldest message that waits.
    pub fn take_message(&self) -> Option<String> {
        let mut passed = self.passed();
        let text = passed.messages.pop_front()?;
        passed.bytes -= text.len();
        Some(text)
    }
}
