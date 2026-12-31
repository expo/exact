//! Compiled app code execution for iOS `background_tasks` and `live_activities` `press`
//! handlers (LLP 1266.003, LLP 1279).

use core::ffi::c_void;
use exact_engine_api::Reply;
use exact_library_session::{abi, Libraries, NoNetwork};
use std::sync::{Arc, Condvar, Mutex};

type ReplyWrite = unsafe extern "C" fn(*mut c_void, *const u8, usize);

fn call_library_background(
    plan: &[u8],
    libraries: &exact_library_session::AppLibraries,
    handler: &str,
    args: &[u8],
    #[cfg(exact_app_http)] http: Option<crate::library_http::Hooks>,
) -> Option<Vec<u8>> {
    let plan = exact_plan::Plan::decode(plan).ok()?;
    let ready = Arc::new((Mutex::new(false), Condvar::new()));
    let wake = ready.clone();
    let mut libs = Libraries::<()>::new(move || {
        let (lock, cv) = &*wake;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cv.notify_one();
    });
    // SAFETY: `libraries` is the app's compiled library table.
    #[cfg(exact_app_http)]
    let installed = match http {
        Some(hooks) => unsafe {
            libs.install(libraries, &abi::Platform::NONE, |grants| {
                exact_library_session::network::Network::new(
                    grants,
                    Arc::new(move || hooks.open_client()),
                )
            })
        },
        None => unsafe { libs.install(libraries, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) },
    };
    #[cfg(not(exact_app_http))]
    let installed =
        unsafe { libs.install(libraries, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) };
    installed.ok()?;
    libs.set_plan(&plan);
    if !libs.ask(0, (), handler, args.to_vec()) {
        return None;
    }
    let reply = loop {
        if let Some((_, reply)) = libs.answers().pop() {
            break reply;
        }
        let (lock, cv) = &*ready;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        while !*done {
            done = cv.wait(done).unwrap_or_else(|e| e.into_inner());
        }
        *done = false;
    };
    drop(libs);
    let Reply::Called(Ok(bytes)) = reply else {
        return None;
    };
    Some(bytes)
}

/// Run a `background_tasks` or `live_activities` `press` handler through the app's compiled
/// library without network transport, writing canonical `exact_plan::Value` bytes to `write`.
///
/// # Safety
/// `plan`, `handler`, and `args` are readable for their lengths; `libraries` is the app's
/// `exact_app_libraries()` table; `write` borrows the reply bytes only during the call.
#[no_mangle]
pub unsafe extern "C" fn exact_library_background_call(
    plan: *const u8,
    plan_len: usize,
    libraries: *const exact_library_session::AppLibraries,
    handler: *const u8,
    handler_len: usize,
    args: *const u8,
    args_len: usize,
    write_ctx: *mut c_void,
    write: Option<ReplyWrite>,
) -> bool {
    let (Some(libraries), Some(write)) = (libraries.as_ref(), write) else {
        return false;
    };
    if plan.is_null() || handler.is_null() || (args_len > 0 && args.is_null()) {
        return false;
    }
    let plan = std::slice::from_raw_parts(plan, plan_len);
    let Ok(handler) = std::str::from_utf8(std::slice::from_raw_parts(handler, handler_len)) else {
        return false;
    };
    let args = if args_len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(args, args_len)
    };
    let Some(bytes) = call_library_background(
        plan,
        libraries,
        handler,
        args,
        #[cfg(exact_app_http)]
        None,
    ) else {
        return false;
    };
    write(write_ctx, bytes.as_ptr(), bytes.len());
    true
}

/// Run a `background_tasks` or `live_activities` `press` handler through the app's compiled
/// library with pooled `URLSession` HTTP requests, writing canonical `exact_plan::Value` bytes
/// to `write`.
///
/// # Safety
/// As for [`exact_library_background_call`], and the HTTP callbacks follow `LibraryHttpPool`.
#[cfg(exact_app_http)]
#[no_mangle]
pub unsafe extern "C" fn exact_library_background_call_http(
    plan: *const u8,
    plan_len: usize,
    libraries: *const exact_library_session::AppLibraries,
    handler: *const u8,
    handler_len: usize,
    args: *const u8,
    args_len: usize,
    open: crate::library_http::OpenPool,
    start: crate::library_http::StartHop,
    cancel: crate::library_http::CancelHop,
    close: crate::library_http::ClosePool,
    write_ctx: *mut c_void,
    write: Option<ReplyWrite>,
) -> bool {
    let (Some(libraries), Some(write)) = (libraries.as_ref(), write) else {
        return false;
    };
    if plan.is_null() || handler.is_null() || (args_len > 0 && args.is_null()) {
        return false;
    }
    let plan = std::slice::from_raw_parts(plan, plan_len);
    let Ok(handler) = std::str::from_utf8(std::slice::from_raw_parts(handler, handler_len)) else {
        return false;
    };
    let args = if args_len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(args, args_len)
    };
    let hooks = crate::library_http::Hooks {
        open,
        start,
        cancel,
        close,
    };
    let Some(bytes) = call_library_background(plan, libraries, handler, args, Some(hooks)) else {
        return false;
    };
    write(write_ctx, bytes.as_ptr(), bytes.len());
    true
}
