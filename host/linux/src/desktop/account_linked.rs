//! The calls that a program with an account answers itself (LLP 1231.000 D23, D29).
use super::*;
use exact_engine_api::{Call, Verdict};
use exact_engine_origin::Collecting;
use script::{Arrived, CollectionCalls};

pub(super) struct Linked {
    calls: CollectionCalls<DoorCapability>,
    /// The login that made the calls.
    generation: u64,
}

impl Linked {
    pub fn new(services: crate::providers::Services, input: Sender<Action>) -> Self {
        Self {
            calls: CollectionCalls::linked(services, input),
            generation: 0,
        }
    }

    /// End the calls of the last login. Nothing that still answers them reaches the next one.
    fn follow(&mut self, generation: u64) {
        if self.generation != generation {
            self.generation = generation;
            self.calls.retire(|_| true);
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
        press: bool,
    ) {
        self.follow(door.generation());
        let Some(engine) = door.engine() else {
            return;
        };
        let cancelled = engine.take_cancelled();
        let ended = |capability: &DoorCapability| {
            cancelled.contains(&Collecting::info(capability.engine()).ticket)
        };
        // An action can cancel the call that it has just sent.
        sent.retain(|call| !ended(&call.capability));
        self.calls.retire(ended);
        self.calls.send(engine, sent, press, |_| None);
    }
}
