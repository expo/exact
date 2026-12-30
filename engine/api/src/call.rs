use crate::Call;
use alloc::borrow::Cow;
#[cfg(exact_app_library)]
use alloc::sync::Arc;
#[cfg(exact_core_no_std)]
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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

    #[cfg(exact_app_library)]
    pub fn with_raw_args(
        capability: C,
        target: String,
        source: String,
        raw_args: crate::RawCallArgs,
    ) -> Self {
        Self {
            capability,
            target,
            source,
            args: Vec::new(),
            raw_args: Some(raw_args),
        }
    }

    /// Hands out the call's arguments in the plan's list value encoding, materializing
    /// pre-encoded flat-record tables on demand so no path can observe empty `args`.
    pub fn args(&self) -> Cow<'_, [u8]> {
        #[cfg(exact_app_library)]
        if let Some(raw) = &self.raw_args {
            return Cow::Owned(raw.to_plan_list_bytes());
        }
        Cow::Borrowed(&self.args)
    }

    /// Takes the call's arguments in the plan's list value encoding without moving other fields.
    pub fn take_args(&mut self) -> Vec<u8> {
        #[cfg(exact_app_library)]
        if let Some(raw) = self.raw_args.take() {
            return raw.to_plan_list_bytes();
        }
        core::mem::take(&mut self.args)
    }

    /// Consumes the call and returns its arguments in the plan's list value encoding.
    pub fn into_args(mut self) -> Vec<u8> {
        self.take_args()
    }

    /// Replaces the encoded plan arguments, clearing any pre-encoded flat-record tables.
    pub fn set_args(&mut self, args: Vec<u8>) {
        self.args = args;
        #[cfg(exact_app_library)]
        {
            self.raw_args = None;
        }
    }

    /// Takes scalar plan argument bytes and zero-copy IBSL table buffers for compiled libraries.
    #[cfg(exact_app_library)]
    pub fn take_library_args(&mut self) -> (Vec<u8>, Vec<(Arc<[u64]>, usize)>) {
        match self.raw_args.take() {
            Some(raw) => raw.into_library_parts(),
            None => (core::mem::take(&mut self.args), Vec::new()),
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

impl<C: PartialEq> PartialEq for Call<C> {
    fn eq(&self, other: &Self) -> bool {
        self.capability == other.capability
            && self.target == other.target
            && self.source == other.source
            && self.args() == other.args()
    }
}

impl<C: Eq> Eq for Call<C> {}

#[derive(Serialize)]
struct CallWire<'a, C> {
    capability: &'a C,
    target: &'a str,
    source: &'a str,
    args: &'a [u8],
}

#[derive(Deserialize)]
struct CallWireOwned<C> {
    capability: C,
    target: String,
    source: String,
    args: Vec<u8>,
}

impl<C: Serialize> Serialize for Call<C> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let args = self.args();
        CallWire {
            capability: &self.capability,
            target: &self.target,
            source: &self.source,
            args: &args,
        }
        .serialize(serializer)
    }
}

impl<'de, C: Deserialize<'de>> Deserialize<'de> for Call<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = CallWireOwned::<C>::deserialize(deserializer)?;
        Ok(Self::new(
            wire.capability,
            wire.target,
            wire.source,
            wire.args,
        ))
    }
}
