//! Linux session test for compiled app code (`app.rs` and `app.c`, LLP 1279).
#![cfg(target_os = "linux")]

use exact_linux;

#[path = "app_code/suite.rs"]
mod suite;

#[test]
fn linux_session_runs_app_rs_and_app_c_end_to_end() {
    suite::run_desktop_session(exact_library_build::Host::Linux, "linux", |_, _| {});
}

#[test]
fn linux_app_rs_combines_with_rust_queries() {
    suite::run_queries_combine(exact_library_build::Host::Linux, "linux");
}
