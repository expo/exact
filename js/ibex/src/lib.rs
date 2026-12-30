//! Native `ibex3` JavaScript carrier behind `exact_js_api::JsEngine` (`LLP 1208` D2–D5).
//!
//! Runtime-only crate (zero compiler / Oxc dependencies — production mobile binaries link
//! ONLY `ibex-vm` + `ibex-seam` + opted-in host crates; P9). Without the `vm` feature only the
//! grants, requests and downloads compile, for app code that needs no engine (`LLP 1279`).
//!
//! Key guarantees:
//! - **Pair C reusable-cage `RealmTemplate` bursts** (D3): compiles/captures one immutable
//!   `RealmTemplate` per verified `.ibc` module with static prelude `HostCap` slots
//!   for console, crypto and clock calls,
//!   verifying top-level init never invokes any prelude capability, and resets a pooled `Vm`
//!   shell in place (~33 µs, zero `mmap`) on every stateless call. Modules that invoke host
//!   capabilities during top-level init automatically fall back to fresh `.ibc` evaluation.
//! - **Direct canonical byte frames** (D2): decodes `exact_plan::Value` bytes directly onto
//!   the `ibex3` VM heap and encodes JS replies directly back to `exact_plan::Value` bytes
//!   using ordinary ECMAScript `[[Get]]` (`LLP 1198.001` D2), eliminating intermediate Rust
//!   `exact_plan::Value` trees.
//! - **Containment**: hard `max_heap_bytes` covering BOTH JS heap objects and external
//!   `ArrayBuffer` backing stores, wall-clock deadline preemption (`vm.set_deadline`),
//!   intrinsic lockdown (`freeze_intrinsics`), disabled `eval`/`Function` (`disable_eval`),
//!   deterministic `DetachedBufferScope` (`BufferOwnership::DetachedOnReturn`), and immediate
//!   VM drop on containment fault (`live_vm_count() == 0`).

#[cfg(feature = "vm")]
pub mod actor;
#[cfg(feature = "vm")]
mod artifact;
#[cfg(feature = "vm")]
use artifact::{check_profile, verified_module, VerifiedModule};
#[cfg(feature = "vm")]
pub use artifact::{
    fetch_grants, grants_plain_http, has_direct_trailer, secret_grants, socket_grants,
    verify_ibc_bytes,
};
pub mod capsec;
pub mod capsec_carriers;
#[cfg(feature = "direct")]
pub mod capsec_direct;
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
