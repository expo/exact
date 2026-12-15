use super::{parse_nm_symbol_line, HashSet, Result};

pub(super) fn verify(
    plan: &exact_plan::Plan,
    calls: bool,
    classes: &HashSet<String>,
    symbols: &str,
) -> Result<()> {
    let open_url = exact_core_plan::open_url_required(plan);
    let wake = exact_core_plan::wakelock_required(plan);
    for (name, required) in [
        ("exact.android.LocalCalls", calls),
        ("exact.android.app.GeneratedLocalCalls", calls),
        ("exact.android.power.WakeNative", wake),
        ("exact.android.OpenUrlNative", open_url),
    ] {
        if classes.contains(name) != required {
            return Err(format!(
                "Android class {name} disagrees with the packaged plan (required={required})"
            ));
        }
    }
    for (name, required) in [
        ("Java_exact_android_LocalCalls_take", calls),
        ("Java_exact_android_LocalCalls_complete", calls),
        ("Java_exact_android_LocalCalls_sample", calls),
        ("Java_exact_android_power_WakeNative_takeDelta", wake),
        ("Java_exact_android_OpenUrlNative_take", open_url),
    ] {
        let exported = symbols
            .lines()
            .filter_map(parse_nm_symbol_line)
            .any(|(ty, symbol)| matches!(ty, 'T' | 'W') && symbol == name);
        if exported != required {
            return Err(format!(
                "Android JNI export {name} disagrees with the packaged plan (required={required})"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "wake_tests.rs"]
mod tests;
