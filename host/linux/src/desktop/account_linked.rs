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
    /// The tickets of the last press that made calls. While another process holds the store, the
    /// door withholds them, and what an edit asked can leave with a later press.
    pressed: Range<Ticket>,
    /// The cancelled tickets whose calls the door can still hold.
    cancelled: Vec<Ticket>,
}

impl Linked {
    pub fn new(services: crate::providers::Services, input: Sender<Action>) -> Self {
        Self {
            calls: CollectionCalls::linked(services, input),
            generation: 0,
            pressed: 0..0,
            cancelled: Vec::new(),
        }
    }

    /// End the calls of the last login. Nothing that still answers them reaches the next one.
    fn follow(&mut self, generation: u64) {
        if self.generation != generation {
            self.generation = generation;
            self.pressed = 0..0;
            self.cancelled.clear();
            self.calls.retire(|_| true);
        }
    }

    /// Allow the calls with these tickets to use the clipboard.
    pub fn press(&mut self, generation: u64, made: Range<Ticket>) {
        self.follow(generation);
        if !made.is_empty() {
            self.pressed = made;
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
        press: bool,
    ) {
        self.follow(door.generation());
        self.cancelled.extend(cancelled);
        let Some(engine) = door.engine() else {
            return;
        };
        let ticket = |capability: &DoorCapability| Collecting::info(capability.engine()).ticket;
        let ended = |capability: &DoorCapability| self.cancelled.contains(&ticket(capability));
        // An action can cancel the call that it has just sent.
        sent.retain(|call| !ended(&call.capability));
        self.calls.retire(ended);
        let pressed = |capability: &DoorCapability| self.pressed.contains(&ticket(capability));
        self.calls.send(engine, sent, press, pressed, |_| None);
        // A door that waits for the store is not settled.
        if door.settled() {
            self.cancelled.clear();
        }
    }
}
