//! The button or the finger that began a press.
use super::*;

#[derive(PartialEq)]
pub(super) enum Holder {
    Button(u32),
    Touch(gdk::EventSequence),
}

#[cfg(feature = "commands")]
impl Holder {
    /// Whether an event is a move of this button or finger.
    pub fn moves(&self, event: &gdk::Event) -> bool {
        match holder(event) {
            Some(holder) => holder == *self,
            None => matches!(self, Holder::Button(_)),
        }
    }
}

pub(super) fn holder(event: &gdk::Event) -> Option<Holder> {
    match event.downcast_ref::<gdk::ButtonEvent>() {
        Some(button) => Some(Holder::Button(button.button())),
        None => event
            .is::<gdk::TouchEvent>()
            .then(|| Holder::Touch(event.event_sequence())),
    }
}
