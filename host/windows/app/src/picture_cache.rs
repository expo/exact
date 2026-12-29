//! A standard window with a private store for declared pictures.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    exact_windows_app::main(exact_windows_api::Runner::PictureCache);
}
