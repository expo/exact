use crate::{Input, Phase, Pinch, Pointer, Wheel};

/// The hover, wheel and pinch steps that the frame thread has yet to take. A step joins the one
/// before it of the same phase, so a surface that was busy finds a few and never a queue.
#[derive(Default)]
pub(crate) struct Steps {
    hover: Option<Pointer>,
    wheel: Vec<Wheel>,
    pinch: Vec<Pinch>,
}
impl Steps {
    /// Any other input keeps its place in the mount's queue, and this ignores it.
    pub(crate) fn add(&mut self, step: Input<'_>) {
        match step {
            Input::Pointer(pointer) => self.hover = Some(pointer),
            Input::Wheel(wheel) => add(&mut self.wheel, wheel),
            Input::Pinch(pinch) => add(&mut self.pinch, pinch),
            _ => {}
        }
    }
    pub(crate) fn take(&mut self) -> Vec<Input<'static>> {
        let hover = self.hover.take().map(Input::Pointer);
        let wheel = self.wheel.drain(..).map(Input::Wheel);
        let pinch = self.pinch.drain(..).map(Input::Pinch);
        hover.into_iter().chain(wheel).chain(pinch).collect()
    }
}

trait Step: Copy {
    fn phase(&self) -> Option<Phase>;
    /// The same step in the middle of a gesture.
    fn going_on(self) -> Self;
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

/// Two gestures of a start, a middle and an end: a scroll with the momentum after it.
const APART: usize = 6;

/// Leaves at most [`APART`] steps, and one that has no phase.
fn add<T: Step>(steps: &mut Vec<T>, mut next: T) {
    let phased = next.phase().is_some();
    let last = |steps: &[T]| {
        steps
            .iter()
            .rposition(|step| step.phase().is_some() == phased)
    };
    if steps.len() >= APART
        && let Some(end) = last(steps)
        && next.phase() == Some(Phase::Down)
        && matches!(steps[end].phase(), Some(Phase::Up | Phase::Cancel))
    {
        // The surface has not heard the last gesture end, so this one goes on with it.
        let mut one = steps.remove(end).going_on();
        one.join(next.going_on());
        next = one;
    }
    match last(steps) {
        Some(at) if steps[at].phase() == next.phase() => steps[at].join(next),
        _ => steps.push(next),
    }
}
