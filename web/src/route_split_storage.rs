use crate::plan::Plan;

fn fnv1a64_hex(seed: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in seed.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// The app's part of the name under which a browser keeps its divider places.
pub(super) fn app_key(plan: &Plan, app_id: Option<&str>) -> String {
    if let Some(id) = app_id.filter(|s| !s.is_empty()) {
        return fnv1a64_hex(id);
    }
    let mut sig = String::new();
    for r in &plan.routes {
        sig.push_str(plan.str(r.name));
        sig.push(':');
        sig.push_str(plan.str(r.pattern));
        sig.push(';');
    }
    fnv1a64_hex(&sig)
}
