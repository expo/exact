//! The values that the app saves for its placed widgets (LLP 1126.000 D8).
use crate::Session;
use exact_core_plan::host_facts::placed_widgets;
use exact_plan::{Plan, TypesId, Value};
use std::ffi::c_void;

const BYTES: usize = 256 * 1024;

/// The rows of the Edit Widget sheet as JSON. A row without an `id` or with that of an earlier
/// one cannot be chosen.
fn rows(plan: &Plan, ty: TypesId, value: &Value) -> Option<String> {
    let row = plan.type_(plan.type_(ty).elem?);
    let names = row.fields.iter().map(|id| plan.str(plan.field(id).name));
    let names: Vec<_> = names.collect();
    let Value::List(list) = value else {
        return None;
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = Vec::new();
    for row in list.iter() {
        let Value::Record(values) = row else {
            return None;
        };
        let texts = values.iter().map(|value| match value {
            Value::Option(text) => text.as_ref().and_then(|text| text.as_str()),
            value => value.as_str(),
        });
        let fields = names.iter().zip(texts);
        let fields = fields.filter_map(|(name, text)| Some((*name, text?)));
        let row: std::collections::BTreeMap<_, _> = fields.collect();
        if row
            .get("id")
            .is_some_and(|id| !id.is_empty() && !id.contains('\0') && seen.insert(*id))
        {
            rows.push(serde_json::json!(row));
        }
    }
    let text = serde_json::Value::Array(rows).to_string();
    (text.len() <= BYTES).then_some(text)
}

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
    let engine = &loaded.engine;
    let Some((ty, value)) = engine.answered_value(names) else {
        return 0;
    };
    let plan = engine.plan();
    let entry = plan.type_(ty).elem.map(|elem| plan.type_(elem));
    let mut fields = entry.into_iter().flat_map(|entry| entry.fields.iter());
    let dated = fields.any(|id| plan.str(plan.field(id).name) == "props");
    let save = if dated {
        exact_plan_observe::save_entries
    } else {
        rows
    };
    let Some(saved) = save(plan, ty, value) else {
        return -1;
    };
    let bytes = session.output(saved);
    (*text, *size) = (bytes.as_ptr(), bytes.len());
    1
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
