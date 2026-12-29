//! Native `ibex3` JavaScript carrier behind `exact_js_api::JsEngine` (`LLP 1208` D2–D5).
//!
//! Runtime-only crate (zero compiler / Oxc dependencies — production mobile binaries link
//! ONLY `ibex-vm` + `ibex-seam` + opted-in host crates; P9). Without the `vm` feature, only
//! the pure-Rust HTTP/grant carriers (`capsec`, `capsec_carriers`, `upload`, `download`) compile
//! so compiled Rust app code (`app.rs`, LLP 1279) links no JavaScript engine.

#[cfg(feature = "vm")]
pub mod actor;
#[cfg(feature = "vm")]
mod artifact;
#[cfg(feature = "vm")]
use artifact::{check_profile, verified_module, VerifiedModule};
#[cfg(feature = "vm")]
pub use artifact::{
    fetch_grants, grants_plain_http, secret_grants, socket_grants, verify_ibc_bytes,
};
pub mod capsec;
pub mod capsec_carriers;
#[cfg(feature = "vm")]
mod capsec_disclosure;
#[cfg(feature = "vm")]
pub mod capsec_secrets;
#[cfg(feature = "vm")]
pub mod carrier;
#[cfg(feature = "vm")]
pub use actor::{ActorState, IbexActorRuntime};
pub use capsec::{BudgetDebit, BudgetLease, CapSecSession, DenialReason, DenialRecord, DenialSink};
#[cfg(feature = "vm")]
pub use capsec::{CapSecResolver, RevocationReport};
#[cfg(feature = "vm")]
pub use carrier::{IbexAppCarrier, IbexCarrierWorker, LocalCall, LocalRequest};
#[cfg(feature = "vm")]
mod clock;
pub mod download;
#[cfg(feature = "vm")]
mod faults;
#[cfg(feature = "vm")]
mod host;
#[cfg(feature = "vm")]
mod runtime;
#[cfg(feature = "vm")]
mod turn_host;
pub mod upload;
#[cfg(feature = "vm")]
pub use runtime::{signatures_from_plan, IbexRuntime};
#[cfg(feature = "vm")]
pub use turn_host::{TurnCall, TurnHost, PUMP_FUEL, TURN_HOST_GLOBAL};
#[cfg(feature = "intl")]
pub mod intl;
#[cfg(feature = "vm")]
mod web_events;
#[cfg(feature = "vm")]
mod wire;

#[cfg(feature = "vm")]
include!("engine.rs");

#[cfg(all(test, feature = "vm"))]
mod tests;

#[cfg(feature = "vm")]
exact_plan::link_ibex_url! { pub mod links; }
