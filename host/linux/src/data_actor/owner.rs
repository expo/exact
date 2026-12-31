//! The engine of a window whose app.ts keeps a client.
use super::Started;
use exact_core_engine::{Capability, CoreEngine};
use exact_engine_api::{Engine, Reply, Verdict};
use exact_plan::Value;

/// What the client asks of the engine, with or without a collection.
pub(crate) trait Owner {
    type Capability: Clone;

    /// Take what the app's other windows changed, and say whether it reset this one.
    fn sync(&mut self) -> bool;
    /// It changes with each reset of the navigation.
    fn epoch(&self) -> u64;
    fn started(&self, cap: &Self::Capability, source: String, args: Vec<u8>) -> Started;
    fn accepts(&self, cap: &Self::Capability) -> bool;
    /// Ask a resource that is still on screen again.
    fn retry(&mut self, cap: &Self::Capability) -> bool;
    fn open(&mut self, cap: &Self::Capability) -> Verdict;
    fn publish(&mut self, cap: &Self::Capability, sequence: u64, value: Value) -> Verdict;
    fn finish(&mut self, cap: &Self::Capability);
    fn deliver(&mut self, cap: &Self::Capability, reply: Reply);
}

impl<const D: bool, const E: bool, const R: bool, const S: u32> Owner for CoreEngine<D, E, R, S> {
    type Capability = Capability;

    fn sync(&mut self) -> bool {
        self.sync_auth_fence()
    }

    fn epoch(&self) -> u64 {
        self.navigation_epoch()
    }

    fn started(&self, cap: &Capability, source: String, args: Vec<u8>) -> Started {
        let info = cap.info();
        Started {
            id: cap.ticket(),
            session: info.session,
            generation: info.generation,
            source,
            args,
            activated: false,
        }
    }

    fn accepts(&self, cap: &Capability) -> bool {
        self.accepts_reply(cap)
    }

    fn retry(&mut self, cap: &Capability) -> bool {
        self.retry_actor_read(cap)
    }

    fn open(&mut self, cap: &Capability) -> Verdict {
        self.open_actor_read(cap)
    }

    fn publish(&mut self, cap: &Capability, sequence: u64, value: Value) -> Verdict {
        self.publish_module_value(cap, sequence, value)
    }

    fn finish(&mut self, cap: &Capability) {
        self.finish_actor_read(cap);
    }

    fn deliver(&mut self, cap: &Capability, reply: Reply) {
        Engine::deliver(self, cap, reply);
    }
}

#[cfg(feature = "origin")]
impl Owner for exact_engine_origin::Collecting {
    type Capability = exact_engine_origin::Capability;

    /// The app of a device-local collection has one window and no account.
    fn sync(&mut self) -> bool {
        false
    }

    fn epoch(&self) -> u64 {
        self.navigation_epoch()
    }

    fn started(&self, cap: &Self::Capability, source: String, args: Vec<u8>) -> Started {
        let info = <Self as Engine>::info(cap);
        Started {
            id: info.ticket,
            session: info.session,
            generation: info.generation,
            source,
            args,
            activated: false,
        }
    }

    fn accepts(&self, cap: &Self::Capability) -> bool {
        self.admit(cap).is_ok()
    }

    fn retry(&mut self, cap: &Self::Capability) -> bool {
        self.retry_actor_read(cap)
    }

    fn open(&mut self, cap: &Self::Capability) -> Verdict {
        self.open_actor_read(cap)
    }

    fn publish(&mut self, cap: &Self::Capability, sequence: u64, value: Value) -> Verdict {
        let verdict = self.publish_module_value(cap, sequence, value);
        while self.run() != Verdict::Idle {}
        verdict
    }

    fn finish(&mut self, cap: &Self::Capability) {
        self.finish_actor_read(cap);
    }

    fn deliver(&mut self, cap: &Self::Capability, reply: Reply) {
        Engine::deliver(self, cap, reply);
    }
}
