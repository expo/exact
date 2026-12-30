//! Everything `script` has, with compiled app code (`app.rs` or `app.c`), direct functions, and
//! pooled WinHTTP.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    exact_windows_app::main(exact_windows_api::Runner::ScriptAppCodeHttp);
}
