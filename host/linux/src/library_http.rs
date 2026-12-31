//! Pooled asynchronous HTTP clients for compiled app code on Linux and Windows (LLP 1279, step 2).
//!
//! Each opened library owns one client, closed when that opening or the session ends, with no
//! process-wide mutable state (P12). Redirects are never followed by the client; `services/http`
//! enforces grants, credential stripping, and literal private-IP rules on every hop.

use exact_service_http::AsyncHttpClient;
use std::sync::Arc;

#[cfg(target_os = "linux")]
pub mod soup;
#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests;
#[cfg(target_os = "windows")]
pub mod winhttp;
#[cfg(target_os = "windows")]
mod winhttp_ca;

/// Opens one pooled asynchronous HTTP client for a single library opening on the current desktop
/// host.
pub fn open_client() -> Result<Arc<dyn AsyncHttpClient>, String> {
    #[cfg(target_os = "linux")]
    {
        soup::open_client()
    }
    #[cfg(target_os = "windows")]
    {
        winhttp::open_client()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("desktop pooled HTTP client is only available on Linux and Windows".into())
    }
}
