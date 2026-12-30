//! What a host needs when its own calls run the turns of the inner engine.
use super::*;

impl Collecting {
    /// Wait to start a subscription whose first sample can write to the collection.
    #[cfg(feature = "app-modules")]
    pub fn collection_opening(&self) -> bool {
        self.state().is_some_and(|state| state.opening())
    }

    /// The inner engine. The host calls [`Collecting::settle`] before another action runs.
    pub fn engine_mut(&mut self) -> &mut CoreEngine {
        &mut self.engine
    }

    /// Admit or discard what the turns from `before` on wrote, follow the height of the
    /// viewport, and publish what the collection owes the screen.
    pub fn settle(&mut self, before: u64) {
        self.after_turns(before);
        let height = self.engine.viewport_height();
        if height != self.viewport.height {
            self.viewport.height = height;
            if let Some(hook) = &self.hook {
                let mut hook = hook.borrow_mut();
                let due = hook.state.set_viewport(height as f64);
                hook.due |= due;
            }
        }
        self.publish_owed();
    }
}
