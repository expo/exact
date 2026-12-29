//! The calls that a program with an account answers itself (LLP 1231.000 D23, D29).
use super::*;
use exact_engine_api::{Call, Ticket, Verdict};
use exact_engine_origin::Collecting;
use script::{Arrived, CollectionCalls};
use std::ops::Range;

pub(super) struct Linked {
    calls: CollectionCalls<DoorCapability>,
    /// The login that made the calls.
    generation: u64,
    /// The tickets of the presses whose calls the door can still hold, and of the last one. While
    /// another process holds the store, the door withholds them, and what an edit asked can leave
    /// with those of a press.
    pressed: Vec<Range<Ticket>>,
    /// The texts that wait with them, by the tickets of their press.
    copied: Vec<(Range<Ticket>, Vec<script::Copied>)>,
    /// Whether these texts leave even if the login ends before the next dispatch.
    outlive: bool,
    /// The cancelled tickets whose calls the door can still hold.
    cancelled: Vec<Ticket>,
}

impl Linked {
    pub fn new(services: crate::providers::Services, input: Sender<Action>) -> Self {
        Self {
            calls: CollectionCalls::linked(services, input),
            generation: 0,
            pressed: Vec::new(),
            copied: Vec::new(),
            outlive: false,
            cancelled: Vec::new(),
        }
    }

    /// Call this before the door answers the calls of the app. The texts that wait were copied
    /// before a sign-out among those calls, so they leave if the login still stands here.
    pub fn expect_sign_out<B: LeasedBackend + 'static>(&mut self, door: &mut AccountDoor<'_, B>) {
        self.outlive = !self.copied.is_empty() && door.stands();
    }

    /// End the calls of the last login. Nothing that still answers them reaches the next one.
    fn follow(&mut self, generation: u64) {
        let outlive = std::mem::take(&mut self.outlive);
        if self.generation != generation {
            self.generation = generation;
            self.pressed.clear();
            for (_, copied) in std::mem::take(&mut self.copied) {
                if outlive {
                    self.calls.send(copied, Vec::new(), |_| false, |_| None);
                }
            }
            self.cancelled.clear();
            self.calls.retire(|_| true);
        }
    }

    /// Allow the calls with these tickets to use the clipboard, and copy the texts of the press.
    pub fn press(&mut self, generation: u64, engine: &mut Collecting, made: Range<Ticket>) {
        self.follow(generation);
        let copied = script::copied(engine);
        if !copied.is_empty() {
            self.copied.push((made.clone(), copied));
        }
        if !made.is_empty() {
            self.pressed.push(made);
        }
    }

    pub fn receive<B: LeasedBackend + 'static>(&mut self, door: &mut AccountDoor<'_, B>) {
        self.follow(door.generation());
        self.calls.receive(|capability, arrived| match arrived {
            Arrived::Reply(reply) => door.deliver(capability, reply),
            Arrived::Value(sequence, value) => {
                // An earlier reply can have ended the login.
                let live = capability.generation() == door.generation();
                let Some(engine) = door.engine().filter(|_| live) else {
                    return Verdict::StaleGeneration;
                };
                let verdict = engine.publish_module_value(capability.engine(), sequence, value);
                while engine.run() != Verdict::Idle {}
                verdict
            }
        });
    }

    pub fn dispatch<B: LeasedBackend + 'static>(
        &mut self,
        door: &mut AccountDoor<'_, B>,
        mut sent: Vec<Call<DoorCapability>>,
        cancelled: Vec<Ticket>,
        withheld: bool,
    ) {
        self.follow(door.generation());
        self.cancelled.extend(cancelled);
        let Some(engine) = door.engine() else {
            return;
        };
        // No press made the texts that are left.
        drop(script::copied(engine));
        let ticket = |capability: &DoorCapability| Collecting::info(capability.engine()).ticket;
        let ended = |capability: &DoorCapability| self.cancelled.contains(&ticket(capability));
        // An action can cancel the call that it has just sent.
        sent.retain(|call| !ended(&call.capability));
        self.calls.retire(ended);
        if withheld {
            return;
        }
        let pressed = |capability: &DoorCapability| {
            let ticket = ticket(capability);
            self.pressed.iter().any(|made| made.contains(&ticket))
        };
        // The calls of several presses can leave together.
        for (made, copied) in std::mem::take(&mut self.copied) {
            let split = |calls: Vec<Call<DoorCapability>>, end| -> (Vec<_>, Vec<_>) {
                let calls = calls.into_iter();
                calls.partition(|call| ticket(&call.capability) < end)
            };
            let (before, rest) = split(sent, made.start);
            let (own, later) = split(rest, made.end);
            self.calls.send(Vec::new(), before, pressed, |_| None);
            self.calls.send(copied, own, pressed, |_| None);
            sent = later;
        }
        self.calls.send(Vec::new(), sent, pressed, |_| None);
        // A door that waits for the store is not settled.
        if door.settled() {
            self.cancelled.clear();
            self.pressed.drain(..self.pressed.len().saturating_sub(1));
        }
    }
}
