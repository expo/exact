//! What the widget extension reads of a session (LLP 1126.000 D5).
use crate::Session;
#[cfg(any(exact_activities, test))]
use exact_plan::{SlotsId, Value};
use std::ffi::c_void;

/// A `time` that ticks: 1 for `relative`, 2 for `timer` and 3 for `countdown`, with its instant
/// in `unix_ms`. Zero for any other node, whose text the scene holds.
///
/// # Safety
/// The session is live and exclusive, and `unix_ms` is writable.
#[cfg_attr(not(feature = "captured-archive"), no_mangle)]
pub unsafe extern "C" fn exact_widget_time(raw: *mut c_void, node: u32, unix_ms: *mut f64) -> u32 {
    let session = &mut *raw.cast::<Session>();
    let time = session
        .engine()
        .ok()
        .and_then(|loaded| loaded.engine.live_time(node));
    let Some((instant, format)) = time else {
        return 0;
    };
    *unix_ms = instant;
    match format {
        "relative" => 1,
        "timer" => 2,
        "countdown" => 3,
        _ => 0,
    }
}

/// The state in `text` for the plan of an activity, or none for the plan of a widget.
#[cfg(any(exact_activities, test))]
fn activity_state(
    plan: &exact_plan::Plan,
    text: &[u8],
) -> Option<Result<(SlotsId, Value), String>> {
    use exact_js_value::{from_json_text, Shape};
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

/// Show the props in `bytes`, one entry that the app saved, or the state of a Live Activity as
/// JSON. False when they have another shape, as those of another version of the app.
///
/// # Safety
/// The session is live, open and exclusive. `bytes` is readable for `len`.
#[cfg_attr(not(feature = "captured-archive"), no_mangle)]
pub unsafe extern "C" fn exact_widget_settle(
    raw: *mut c_void,
    bytes: *const u8,
    len: usize,
) -> bool {
    let session = &mut *raw.cast::<Session>();
    let text = std::slice::from_raw_parts(bytes, len);
    crate::watch_state::settle(session, |plan| {
        #[cfg(any(exact_activities, test))]
        if let Some(state) = activity_state(plan, text) {
            return Ok(vec![state?]);
        }
        exact_plan_observe::restore_snapshot(plan, text).map(|props| vec![props])
    })
}

/// Show the widget with the choices in `bytes`, each a parameter's name and its value separated
/// by NUL. A value that this version of the app does not offer leaves the default. A chosen row of
/// the app is any text, and `none` until the person chooses.
///
/// # Safety
/// The session is live, open and exclusive. `bytes` is readable for `len`.
#[cfg_attr(not(feature = "captured-archive"), no_mangle)]
pub unsafe extern "C" fn exact_widget_choose(
    raw: *mut c_void,
    bytes: *const u8,
    len: usize,
) -> bool {
    let session = &mut *raw.cast::<Session>();
    let text = crate::captured_session::read(bytes, len);
    let loaded = session.engine().ok();
    let defaults = loaded.and_then(|loaded| loaded.engine.slot_by_name("snapshot_configuration"));
    let defaults = defaults.cloned();
    crate::watch_state::settle(session, |plan| {
        Ok(vec![exact_plan_observe::restore_choices(
            plan,
            defaults.as_ref(),
            text?,
        )?])
    })
}

#[cfg(any(feature = "ibex-carrier", test))]
fn refresh_plan(plan: &[u8]) -> Option<exact_plan::Plan> {
    use exact_plan::{Plan, TypeKind};

    let mut parts = plan.splitn(2, |byte| *byte == 0);
    let kind = std::str::from_utf8(parts.next()?).ok()?;
    let plan = Plan::decode_snapshot(parts.next()?, kind).ok()?;
    let source = plan.source(plan.snapshot_refresh?);
    let param = plan.source_param(source.params.iter().next()?);
    if source.params.len != 1 || plan.type_(param.ty).kind != TypeKind::Number {
        return None;
    }

    let slot = plan
        .slots
        .iter()
        .find(|slot| plan.str(slot.name) == "snapshot_props")?;
    let result = plan.type_(source.ty);
    let entry = plan.type_(result.elem?);
    let mut fields = entry.fields.iter().map(|id| plan.field(id));
    let date = fields.next()?;
    let props = fields.next()?;
    if result.kind != TypeKind::List
        || entry.kind != TypeKind::Record
        || entry.fields.len != 2
        || plan.str(date.name) != "date"
        || plan.type_(date.ty).kind != TypeKind::Number
        || plan.str(props.name) != "props"
        || props.ty != slot.ty
        || plan.type_(props.ty).kind != TypeKind::Record
    {
        return None;
    }
    Some(plan)
}

#[cfg(any(feature = "ibex-carrier", test))]
fn refresh_config() -> exact_js_api::EngineConfig {
    exact_js_api::EngineConfig {
        memory_limit_bytes: 8 << 20,
        runaway_timeout_ms: 500,
        grant_limit: Some(Default::default()),
        ..Default::default()
    }
}

#[cfg(any(feature = "ibex-carrier", test))]
fn timeline(plan: &exact_plan::Plan, value: exact_plan::Value) -> Option<String> {
    let ty = plan.source(plan.snapshot_refresh?).ty;
    if !value.conforms(plan, ty) {
        return None;
    }
    exact_plan_observe::save_widget_value(plan, ty, &value)
}

#[cfg(any(feature = "ibex-carrier", test))]
fn refresh(plan: &[u8], ibc: &[u8], now_ms: f64) -> Option<String> {
    use exact_js_ibex::{signatures_from_plan, IbexRuntime};
    let plan = refresh_plan(plan)?;
    let name = plan.str(plan.source(plan.snapshot_refresh?).name);
    let signatures = signatures_from_plan(&plan).ok()?;
    let mut runtime =
        IbexRuntime::from_bytecode("widget.ibc", ibc.to_vec(), signatures, refresh_config())
            .ok()?;
    let value = runtime
        .call(name, &[exact_plan::Value::Number(now_ms)])
        .ok()?;
    timeline(&plan, value)
}

/// Run the snapshot's refresh without an app session. The plan follows the NUL-terminated
/// widget kind. Return the timeline length, including zero for an empty list, or -1 on failure.
///
/// # Safety
/// The inputs are readable for their lengths. The output is writable for `capacity` bytes
/// and disjoint from the inputs.
#[cfg(any(feature = "ibex-carrier", test))]
#[cfg_attr(not(feature = "captured-archive"), no_mangle)]
pub unsafe extern "C" fn exact_widget_refresh(
    plan: *const u8,
    plan_len: usize,
    ibc: *const u8,
    ibc_len: usize,
    now_ms: f64,
    out: *mut u8,
    capacity: usize,
) -> isize {
    run_refresh(
        (plan, plan_len),
        (ibc, ibc_len),
        now_ms,
        out,
        capacity,
        refresh,
    )
}

#[cfg(any(feature = "ibex-carrier", test))]
unsafe fn run_refresh(
    (plan, plan_len): (*const u8, usize),
    (ibc, ibc_len): (*const u8, usize),
    now_ms: f64,
    out: *mut u8,
    capacity: usize,
    run: impl FnOnce(&[u8], &[u8], f64) -> Option<String>,
) -> isize {
    if plan.is_null() || ibc.is_null() || out.is_null() || !now_ms.is_finite() {
        return -1;
    }
    let plan = std::slice::from_raw_parts(plan, plan_len);
    let ibc = std::slice::from_raw_parts(ibc, ibc_len);
    let Some(text) = run(plan, ibc, now_ms) else {
        return -1;
    };
    if text.len() > capacity {
        return -1;
    }
    out.copy_from_nonoverlapping(text.as_ptr(), text.len());
    text.len() as isize
}

#[cfg(any(
    test,
    all(
        feature = "ibex-carrier",
        exact_app_http,
        exact_app_secrets,
        target_os = "macos"
    )
))]
#[path = "widget_auth.rs"]
mod auth;

#[cfg(test)]
#[path = "widget_tests.rs"]
mod tests;
