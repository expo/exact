//! Writes a launch's crash marker when a fatal signal ends the process (LLP 1193 D1.5).

use crate::CrashMarkerSlot;
use std::ffi::{c_int, c_void};
use std::mem::{zeroed, MaybeUninit};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};

const SIGNALS: [c_int; 6] = [
    libc::SIGABRT,
    libc::SIGTRAP,
    libc::SIGILL,
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGFPE,
];

struct Fault {
    slot: CrashMarkerSlot,
    previous: [libc::sigaction; SIGNALS.len()],
}

/// A process has one handler for each signal, and the handler takes no argument of ours, so it
/// finds the marker here (P12). A replaced value is never freed, because a handler can be
/// reading it. An app opens one host for a launch.
static FAULT: AtomicPtr<Fault> = AtomicPtr::new(null_mut());

/// From now on a fatal signal writes `marker`, then takes its course: the action that was there
/// before, like that of a crash reporter, handles the same fault.
///
/// # Safety
/// `marker` is null or an unreleased handle from
/// [`crate::exact_delivery_crash_marker_retain`]. Call this on the main thread.
#[no_mangle]
pub unsafe extern "C" fn exact_delivery_catch_crashes(marker: *const c_void) {
    let Some(slot) = marker.cast::<CrashMarkerSlot>().as_ref() else {
        return;
    };
    let installed = FAULT.load(Ordering::Acquire).as_ref();
    let previous = installed.map_or_else(
        || {
            SIGNALS.map(|signal| {
                let mut action = zeroed();
                libc::sigaction(signal, null(), &mut action);
                action
            })
        },
        |fault| fault.previous,
    );
    let fault = Box::new(Fault {
        slot: slot.clone(),
        previous,
    });
    FAULT.store(Box::into_raw(fault), Ordering::Release);
    if installed.is_some() {
        return;
    }
    give_main_thread_a_signal_stack();
    let mut action: libc::sigaction = zeroed();
    action.sa_sigaction = on_fault as *const () as usize;
    action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
    for signal in SIGNALS {
        libc::sigaction(signal, &action, null_mut());
    }
}

/// A handler for a stack overflow has no room on the stack that overflowed.
unsafe fn give_main_thread_a_signal_stack() {
    let mut stack: libc::stack_t = zeroed();
    if libc::sigaltstack(null(), &mut stack) == 0 && stack.ss_flags & libc::SS_DISABLE != 0 {
        let space = vec![MaybeUninit::<u8>::uninit(); libc::SIGSTKSZ].leak();
        stack.ss_sp = space.as_mut_ptr().cast();
        stack.ss_size = space.len();
        stack.ss_flags = 0;
        libc::sigaltstack(&stack, null_mut());
    }
}

/// Calls only functions that are safe in a signal handler.
unsafe extern "C" fn on_fault(signal: c_int, _: *mut libc::siginfo_t, context: *mut c_void) {
    let Some(fault) = FAULT.load(Ordering::Acquire).as_ref() else {
        return;
    };
    // The clock of `DispatchTime`, which dates the first pixel.
    let mut now: libc::timespec = zeroed();
    libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut now);
    fault
        .slot
        .mark(now.tv_sec as u64 * 1_000 + now.tv_nsec as u64 / 1_000_000);
    if let Some(index) = SIGNALS.iter().position(|caught| *caught == signal) {
        libc::sigaction(signal, &fault.previous[index], null_mut());
    }
    // An instruction at fault runs again and faults again, so a crash report names its address.
    // A call like `abort` or `raise` does not repeat.
    if comes_from_a_call(signal, context) {
        libc::raise(signal);
    }
}

/// No instruction causes `SIGABRT`. For the others the last exception of the thread tells: it was
/// a system call (`SVC` in `ESR_EL1.EC`) when a call sent the signal.
#[cfg(target_arch = "aarch64")]
unsafe fn comes_from_a_call(signal: c_int, context: *mut c_void) -> bool {
    let context = &*context.cast::<libc::ucontext_t>();
    signal == libc::SIGABRT || (*context.uc_mcontext).__es.__esr >> 26 == 0x15
}

/// On x86 the instruction behind `SIGTRAP`, `int3`, does not repeat either.
#[cfg(not(target_arch = "aarch64"))]
unsafe fn comes_from_a_call(signal: c_int, _: *mut c_void) -> bool {
    matches!(signal, libc::SIGABRT | libc::SIGFPE | libc::SIGTRAP)
}
