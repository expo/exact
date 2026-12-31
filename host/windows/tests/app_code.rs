//! Windows headless session test for compiled app code (`app.rs` and `app.c`, LLP 1279).
//! Reuses the shared `fixture.rs`, `fixture.c`, and `suite.rs`, compiles real Windows DLLs with
//! MSVC, and opens no window on the signed-in desktop.
#![cfg(windows)]

use display as exact_linux;
use exact_plan::Value;
use exact_windows::{Answer, Calls, Program, Sources};

#[path = "../../linux/tests/app_code/suite.rs"]
mod suite;

struct AdmitProbe {
    sources: Vec<String>,
}

impl Calls for AdmitProbe {
    fn call(&mut self, _: &str, _: &[Value], _: Answer) {}
}

impl Sources for AdmitProbe {
    const NAMES: &'static [&'static str] = &[];
    const DATA: bool = true;

    fn answers(&self, name: &str) -> bool {
        self.sources.iter().any(|s| s == name)
    }
}

#[test]
fn windows_session_runs_app_rs_and_app_c_end_to_end() {
    suite::run_desktop_session(
        exact_library_build::Host::Windows,
        "windows",
        |plan, calls| {
            let probe = AdmitProbe {
                sources: vec![
                    "greeting".into(),
                    "slow".into(),
                    "fast".into(),
                    "burst".into(),
                    "spawnBg".into(),
                    "writeThenPanic".into(),
                    "sumOrders".into(),
                    "denied".into(),
                    "orders".into(),
                    "directTotal".into(),
                ],
            };
            assert!(calls.app_code.answers("greeting"));
            assert!(calls.app_code.answers("sumOrders"));
            #[cfg(feature = "shell")]
            Program::admit_with(plan.clone(), "/", &probe).unwrap();
            #[cfg(not(feature = "shell"))]
            let _ = (&plan, &probe);
        },
    );
}

#[test]
fn windows_app_rs_combines_with_rust_queries() {
    suite::run_queries_combine(exact_library_build::Host::Windows, "windows");
}
