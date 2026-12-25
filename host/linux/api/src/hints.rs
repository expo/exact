//! Hints that `interestfor` names (LLP 1231.000 D27).
use super::*;
use std::collections::BTreeSet;

/// Hover and focus delays in milliseconds. `None` keeps GTK's delay.
pub type Delays = [Option<u16>; 2];

pub(super) fn unset(delays: &Delays) -> bool {
    *delays == Delays::default()
}

/// Read the delays for a plan that shows a hint.
pub(super) fn delays(manifest: &serde_json::Value, plan: &Plan) -> Result<Delays, String> {
    let settings = &manifest["web_tooltips"];
    if settings.is_null() || named(plan).is_empty() {
        return Ok(Delays::default());
    }
    let delay = |name: &str| match &settings[name] {
        serde_json::Value::Null => Ok(None),
        value => (value.as_u64().and_then(|v| u16::try_from(v).ok()))
            .map(Some)
            .ok_or_else(|| {
                format!("Set web_tooltips.{name} in app.json to a whole number from 0 to 65535.")
            }),
    };
    Ok([delay("hover_delay_ms")?, delay("focus_delay_ms")?])
}

/// The ids that `interestfor` names.
pub(super) fn named(plan: &Plan) -> BTreeSet<&str> {
    let props = plan.bindings.iter();
    props
        .filter(|b| b.kind == BindingKind::Prop && b.id == PropId::Interestfor as u16)
        .filter_map(|b| exact_core_plan::direct(plan.code(b.expr), exact_plan::Opcode::Str))
        .map(|id| plan.str(exact_plan::StrId(id)))
        .collect()
}
