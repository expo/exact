//! The values that the app saves for its placed widgets (LLP 1126.000 D8).
use crate::Session;
use exact_core_plan::host_facts::placed_widgets;
use std::ffi::c_void;

/// Put the saved text of a value in `text`, which lives until the session's next output: the dated
/// props of a widget, or the rows that its Edit Widget sheet offers. `names`
/// holds the value and the resources that it reads, separated by NUL. Answers 0 while a resource
/// has no answer, and -1 for a value that is too large.
///
/// # Safety
/// The session is live and exclusive. `names` is readable for `len`; `text` and `size` are writable.
#[no_mangle]
pub unsafe extern "C" fn exact_session_widget_values(
    raw: *mut c_void,
    names: *const u8,
    len: usize,
    text: *mut *const u8,
    size: *mut usize,
) -> i32 {
    let session = &mut *raw.cast::<Session>();
    let (Ok(names), Ok(loaded)) = (crate::read(names, len), session.engine()) else {
        return 0;
    };
    let saved = match snapshot(&loaded.engine, names) {
        Ok(value) => value,
        Err(status) => return status,
    };
    let bytes = session.output(saved);
    (*text, *size) = (bytes.as_ptr(), bytes.len());
    1
}

/// Read the current value from the engine that owns the displayed view.
pub fn snapshot(engine: &crate::CoreEngine, names: &str) -> Result<String, i32> {
    let (ty, value) = engine.answered_value(names).ok_or(0)?;
    exact_plan_observe::save_widget_value(engine.plan(), ty, value).ok_or(-1)
}

/// `json` holds the answer to `placedWidgets(kind=…)` for `kind`. Answers as [`crate::take_facts`]
/// does.
///
/// # Safety
/// The caller exclusively owns this live session for the turn. `kind` and `json` are readable for
/// their lengths.
#[no_mangle]
pub unsafe extern "C" fn exact_session_placed_widgets(
    raw: *mut c_void,
    kind: *const u8,
    kind_len: usize,
    json: *const u8,
    len: usize,
) -> i32 {
    let session = &mut *raw.cast::<Session>();
    let texts = crate::read(kind, kind_len).and_then(|kind| Ok((kind, crate::read(json, len)?)));
    if let (Ok((kind, _)), Ok(state)) = (&texts, session.engine()) {
        let plan = state.engine.plan();
        if !plan.resources.iter().any(|row| {
            plan.str(row.source) == exact_plan::PLACED_WIDGETS
                && exact_core_plan::host_facts::literal_target(plan, row) == Some(*kind)
        }) {
            return 0;
        }
    }
    crate::take_facts(session, texts, |facts, (kind, json)| {
        facts.surfaces.insert(placed_widgets(kind), json.into());
    })
}

#[cfg(test)]
#[path = "widget_values_tests.rs"]
mod tests;

/// A module wake has the source's typed reply but no engine or window.
fn wake_values(plan: &[u8], handler: &str, reply: &[u8]) -> Option<String> {
    let plan = exact_plan::Plan::decode(plan).ok()?;
    let source = plan.app_sources().find(|s| plan.str(s.name) == handler)?;
    let value = exact_plan::Value::from_bytes(reply).ok()?;
    if !value.conforms(&plan, source.ty) {
        return None;
    }
    let entry = plan.type_(plan.type_(source.ty).elem?);
    let props = entry
        .fields
        .iter()
        .map(|id| plan.field(id))
        .find(|f| plan.str(f.name) == "props")?;
    exact_plan_observe::save_entries(&plan, props.ty, &value)
}

/// Write a timeline in the same format as the foreground session. Zero clears it.
/// A short buffer returns -1. Invalid input returns -2 and keeps the previous file.
///
/// # Safety
/// The three inputs are readable for their lengths and output is writable for capacity bytes.
#[no_mangle]
pub unsafe extern "C" fn exact_widget_wake_values(
    plan: *const u8,
    plan_len: usize,
    name: *const u8,
    name_len: usize,
    reply: *const u8,
    reply_len: usize,
    output: *mut u8,
    capacity: usize,
) -> isize {
    if plan.is_null()
        || plan_len == 0
        || name.is_null()
        || name_len == 0
        || reply.is_null()
        || reply_len == 0
        || output.is_null()
    {
        return -2;
    }
    let Ok(handler) = crate::read(name, name_len) else {
        return -2;
    };
    let plan = std::slice::from_raw_parts(plan, plan_len);
    let reply = std::slice::from_raw_parts(reply, reply_len);
    let Some(text) = wake_values(plan, handler, reply) else {
        return -2;
    };
    if text.len() > capacity {
        return -1;
    }
    std::ptr::copy_nonoverlapping(text.as_ptr(), output, text.len());
    text.len() as isize
}
