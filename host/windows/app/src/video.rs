//! The packaged player adds video to the program for WebSockets.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    exact_windows_app::main(exact_windows_api::Runner::Video);
}
