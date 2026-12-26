//! ActivityKit's side of `exactActivities()` and of the sends that start, update and end a
//! Live Activity (LLP 1126.001 WP9).
use crate::Session;
use exact_core_engine::ActivitySend;
use exact_engine_api::{CallFailure, CallFailureKind, Engine as _, Reply};
use exact_js_value::{from_json_text, to_json, Shape};
use exact_plan::{Plan, SlotsId, Value};
use serde_json::{json, Value as Json};
use std::ffi::c_void;

/// `json` holds the fields of `exactActivities()`. Answers 1 when the session has something to
/// take, 0 when nothing it reads changed or it is not open yet, and -1 with the session's error
/// when it refuses.
///
/// # Safety
/// The caller exclusively owns this live session for the turn. `json` is readable for `len`.
#[no_mangle]
pub unsafe extern "C" fn exact_session_activities(
    raw: *mut c_void,
    json: *const u8,
    len: usize,
) -> i32 {
    let session = &mut *raw.cast::<Session>();
    let json = crate::read(json, len);
    let result = json.and_then(|json| {
        let engine = &mut session.engine()?.engine;
        let changed = engine.try_update_host_facts(|facts| {
            facts.activities_linked = true;
            facts.activities_json = Some(json.into());
            Ok(())
        });
        Ok(changed.map_err(|_| "the activity facts were refused")? && engine.is_open())
    });
    let changed = result == Ok(true);
    if session.record(result.map(drop)) && (!changed || session.run()) {
        changed.into()
    } else {
        -1
    }
}

/// The state in `text` for the plan of an activity, or none for the plan of a widget.
pub(crate) fn state(plan: &Plan, text: &[u8]) -> Option<Result<(SlotsId, Value), String>> {
    let mut slots = plan.slots.iter();
    let index = slots.position(|slot| plan.str(slot.name) == "snapshot_state")?;
    let id = SlotsId(index as u32);
    let text = std::str::from_utf8(text).ok();
    let shape = Shape::from_plan(plan, plan.slot(id).ty).ok();
    let value = text
        .zip(shape)
        .and_then(|(text, shape)| from_json_text(text, &shape).ok());
    Some(
        value
            .map(|value| (id, value))
            .ok_or("the state has another shape".into()),
    )
}

/// `["7", "startActivity", "departure", { … }]`: the ticket, the name and the arguments.
fn row(plan: &Plan, send: &ActivitySend) -> Vec<Json> {
    let ticket = send.capability.ticket().to_string();
    let args = send.args.iter();
    let args =
        args.filter_map(|(value, ty)| to_json(value, &Shape::from_plan(plan, *ty).ok()?).ok());
    [ticket.into(), send.name.into()]
        .into_iter()
        .chain(args)
        .collect()
}

/// Put the sends that wait in `text`, as a JSON array that lives until the session's next output.
/// Answers whether there is one. The host answers each with `exact_session_activity_answer`.
///
/// # Safety
/// The session is live and exclusive. `text` and `size` are writable.
#[no_mangle]
pub unsafe extern "C" fn exact_session_activity_sends(
    raw: *mut c_void,
    text: *mut *const u8,
    size: *mut usize,
) -> bool {
    let session = &mut *raw.cast::<Session>();
    let Ok(loaded) = session.engine() else {
        return false;
    };
    let sends = loaded.engine.take_activity_sends();
    if sends.is_empty() {
        return false;
    }
    let plan = loaded.engine.plan();
    let rows: Vec<_> = sends.iter().map(|send| row(plan, send)).collect();
    let waiting = sends.into_iter().map(|send| send.capability);
    session.activity_sends.extend(waiting);
    let bytes = session.output(json!(rows).to_string());
    (*text, *size) = (bytes.as_ptr(), bytes.len());
    true
}

/// What a refusal of ActivityKit means, for the app's log and `failure`.
fn reason(code: &str) -> &'static str {
    match code {
        "denied" => "Live Activities are off for this app in Settings",
        "visibility" => "an activity starts only while the app is in front",
        "limit" => "too many activities are active",
        "size" => "the state takes more than 4 KB",
        "unknown" => "no activity has this id",
        "unsupported" => "this version of iOS shows no activity",
        _ => "ActivityKit refused it",
    }
}

/// Answer a send with the activity's id, or with the code of a refusal. Answers whether the
/// session has something to take.
///
/// # Safety
/// The caller exclusively owns this live session. `text` is readable for `len`.
#[no_mangle]
pub unsafe extern "C" fn exact_session_activity_answer(
    raw: *mut c_void,
    ticket: u64,
    done: bool,
    text: *const u8,
    len: usize,
) -> bool {
    let session = &mut *raw.cast::<Session>();
    let waiting = &mut session.activity_sends;
    let at = waiting.iter().position(|c| c.ticket() == ticket);
    let (Some(at), Ok(text)) = (at, crate::read(text, len)) else {
        return false;
    };
    let capability = waiting.swap_remove(at);
    let answer = if done {
        Ok(Value::record(vec![Value::str(text)]).to_bytes())
    } else {
        let kind = CallFailureKind::Unavailable;
        Err(CallFailure::with_source_code(
            kind,
            reason(text),
            Some(text.into()),
        ))
    };
    let settle = session.settler();
    let Ok(loaded) = session.engine() else {
        return false;
    };
    let before = loaded.engine.next_turn_index();
    let _ = loaded.engine.deliver(&capability, Reply::Called(answer));
    if loaded.engine.next_turn_index() == before {
        return false;
    }
    settle(loaded);
    true
}
