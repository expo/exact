//! The stack of the compiler's programs.

use std::process::ExitCode;

/// Runs `program`, all that a compiler program does, with a stack of 8 MiB.
///
/// @ref LLP 1035.005 D2 — Windows reserves 1 MiB for the main thread, on which a debug build
/// cannot compile the supported 256-site depth. Elsewhere the main thread has 8 MiB already.
pub fn with_compiler_stack(program: fn() -> ExitCode) -> ExitCode {
    if cfg!(not(windows)) {
        return program();
    }
    std::thread::Builder::new()
        .name("compiler".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(program)
        .expect("cannot start the compiler's thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}
