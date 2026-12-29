use crate::Call;
#[cfg(exact_core_no_std)]
use alloc::{string::String, vec::Vec};

impl<C> Call<C> {
    pub fn new(capability: C, target: String, source: String, args: Vec<u8>) -> Self {
        Self {
            capability,
            target,
            source,
            args,
            #[cfg(exact_app_library)]
            raw_args: None,
        }
    }

    pub fn map_capability<D>(self, wrap: impl FnOnce(C, &str) -> D) -> Call<D> {
        let capability = wrap(self.capability, &self.target);
        Call {
            capability,
            target: self.target,
            source: self.source,
            args: self.args,
            #[cfg(exact_app_library)]
            raw_args: self.raw_args,
        }
    }
}
