//! Integration test for compiled app code in iOS `background_tasks` and `live_activities` `press`
//! handlers (LLP 1266.003, LLP 1279), running `exact_library_background_call` directly without an
//! Ibex JavaScript engine.
#![cfg(exact_app_library)]

use core::ffi::c_void;
use exact_app::__private::{Answer, Answering, App, RawTable as Table, Value};
use exact_app::Error;
use exact_apple_session::library_background::exact_library_background_call;
use exact_library_session::{abi, AppLibraries};
use std::rc::Rc;
use std::sync::OnceLock;

#[derive(Default)]
struct BgApp;

impl App for BgApp {
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("syncFeed", [Value::Text(tag)]) => {
                    Ok(Answer::Value(Value::Text(format!("synced:{tag}"))))
                }
                ("bumpActivity", [Value::Number(n)]) => Ok(Answer::Value(Value::Number(*n + 1.0))),
                _ => Err(Error::code("E_UNKNOWN", source)),
            }
        })
    }
}

unsafe extern "C" fn bg_entry(_: *const abi::Platform) -> *const abi::Library {
    static LIB: OnceLock<abi::Library> = OnceLock::new();
    LIB.get_or_init(|| {
        exact_app::__private::library::<BgApp>(
            exact_app::__private::exports(&["syncFeed", "bumpActivity"]),
            &[],
        )
    })
}

unsafe extern "C" fn capture_reply(ctx: *mut c_void, ptr: *const u8, len: usize) {
    let out = &mut *(ctx as *mut Vec<u8>);
    out.clear();
    if !ptr.is_null() && len > 0 {
        out.extend_from_slice(std::slice::from_raw_parts(ptr, len));
    }
}

#[test]
fn compiled_library_answers_background_task_and_live_activity_press_without_ibex() {
    let plan = contract::compile(
        r#"component App:
  mutation synced as shape string
  mutation bumped as shape number
  action sync:
    send synced = syncFeed("daily")
  action bump:
    send bumped = bumpActivity(41)
  view:
    column:
      button "Sync" press=sync
      button "Bump" press=bump
"#,
    )
    .unwrap()
    .encode();

    let entries: &'static [abi::Entry] = &[bg_entry as abi::Entry];
    let libraries = AppLibraries::linked(entries, "");

    // 1. Background refresh handler.
    let args = exact_plan::Value::list(vec![exact_plan::Value::from("daily")]).to_bytes();
    let mut reply = Vec::new();
    // SAFETY: `plan`, `libraries`, handler name, and `args` remain valid for the duration of the call.
    let ok = unsafe {
        exact_library_background_call(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"syncFeed".as_ptr(),
            b"syncFeed".len(),
            args.as_ptr(),
            args.len(),
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert!(ok, "background refresh handler should succeed");
    assert_eq!(
        exact_plan::Value::from_bytes(&reply).unwrap(),
        exact_plan::Value::from("synced:daily")
    );

    // 2. Live activity press handler.
    let press_args = exact_plan::Value::list(vec![exact_plan::Value::Number(41.0)]).to_bytes();
    reply.clear();
    let ok = unsafe {
        exact_library_background_call(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"bumpActivity".as_ptr(),
            b"bumpActivity".len(),
            press_args.as_ptr(),
            press_args.len(),
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert!(ok, "live activity press handler should succeed");
    assert_eq!(
        exact_plan::Value::from_bytes(&reply).unwrap(),
        exact_plan::Value::Number(42.0)
    );

    // 3. Handler not exported by compiled app code returns false so mixed hosts can fall back.
    reply.clear();
    let ok = unsafe {
        exact_library_background_call(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"tsOnlyHandler".as_ptr(),
            b"tsOnlyHandler".len(),
            [].as_ptr(),
            0,
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert!(!ok, "non-compiled handler must return false for fallback");
    assert!(reply.is_empty());
}
