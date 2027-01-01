use crate::{Input, Phase, Pinch, Pointer, Wheel};

/// A frame takes contacts in order. Wheel and pinch steps of the same phase combine.
#[derive(Default)]
pub(crate) struct Steps {
    contacts: Vec<Pointer>,
    held: u16,
    hover: Option<Pointer>,
    wheel: Vec<Wheel>,
    pinch: Vec<Pinch>,
}
impl Steps {
    /// Any other input travels through the mount or waits as a [`Typed`](crate::Typed).
    pub(crate) fn add(&mut self, step: Input<'_>) {
        match step {
            Input::Pointer(p) if matches!(p.phase, Phase::Hover | Phase::Leave) => {
                self.hover = Some(p)
            }
            Input::Pointer(p) if p.contact < 16 => {
                // A busy frame can miss a move or a new press, never the end of an admitted press.
                let bit = 1 << p.contact;
                match p.phase {
                    Phase::Down if self.held & bit == 0 && self.contacts.len() < 240 => {
                        self.held |= bit
                    }
                    Phase::Move if self.held & bit != 0 && self.contacts.len() < 240 => {}
                    Phase::Up | Phase::Cancel if self.held & bit != 0 => self.held &= !bit,
                    _ => return,
                }
                self.contacts.push(p);
            }
            Input::Wheel(wheel) => add(&mut self.wheel, wheel),
            Input::Pinch(pinch) => add(&mut self.pinch, pinch),
            _ => {}
        }
    }
    pub(crate) fn take(&mut self) -> Vec<Input<'static>> {
        let hover = self.hover.take().map(Input::Pointer);
        let wheel = self.wheel.drain(..).map(Input::Wheel);
        let pinch = self.pinch.drain(..).map(Input::Pinch);
        self.contacts
            .drain(..)
            .map(Input::Pointer)
            .chain(hover)
            .chain(wheel)
            .chain(pinch)
            .collect()
    }
}

trait Step: Copy {
    fn phase(&self) -> Option<Phase>;
    /// The same step in the middle of a gesture.
    fn going_on(self) -> Self;
    /// Whether a step of the same phase adds up with this one.
    fn joins(&self, _next: &Self) -> bool {
        true
    }
    /// Adds a later step of the same phase.
    fn join(&mut self, next: Self);
}
impl Step for Wheel {
    fn phase(&self) -> Option<Phase> {
        self.phase
    }
    fn going_on(mut self) -> Self {
        self.phase = Some(Phase::Move);
        self
    }
    /// One with Control zooms where a plain one scrolls.
    fn joins(&self, next: &Self) -> bool {
        self.modifiers == next.modifiers
    }
    fn join(&mut self, mut next: Self) {
        next.delta = [0, 1].map(|axis| self.delta[axis] + next.delta[axis]);
        *self = next;
    }
}
impl Step for Pinch {
    fn phase(&self) -> Option<Phase> {
        Some(self.phase)
    }
    fn going_on(mut self) -> Self {
        self.phase = Phase::Move;
        self
    }
    fn join(&mut self, mut next: Self) {
        next.scale *= self.scale;
        *self = next;
    }
}

/// The gestures that a busy surface finds: a scroll and the momentum after it.
const APART: usize = 2;

/// Adds a step to the ones that wait. The ones of a phase wait once for each set of modifiers, so
/// their number has a bound.
fn add<T: Step>(steps: &mut Vec<T>, mut next: T) {
    let ends = |step: &T| matches!(step.phase(), Some(Phase::Up | Phase::Cancel));
    if next.phase() == Some(Phase::Down)
        && steps.iter().filter(|step| ends(step)).count() == APART
        && let Some(end) = steps.iter().rposition(|step| step.phase().is_some())
        && ends(&steps[end])
    {
        // The surface has not heard the last gesture end, so this one goes on with it.
        let ended = steps.remove(end).going_on();
        add(steps, ended);
        next = next.going_on();
    }
    let phase = next.phase();
    let same = steps
        .iter_mut()
        .rev()
        .filter(|step| step.phase().is_some() == phase.is_some())
        .take_while(|step| step.phase() == phase)
        .find(|step| step.joins(&next));
    match same {
        Some(step) => step.join(next),
        None => steps.push(next),
    }
}
