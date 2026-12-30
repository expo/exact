//! Everything `standard` has, with compiled app code (`app.rs` or `app.c`) and no JS engine.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    exact_windows_app::main(exact_windows_api::Runner::AppCode);
}
