//! Link haptic commands, press feedback and cue playback into the selected host.
use exact_apple_stamp::haptics::Patterns;
use serde_json::Value;
use std::path::Path;

pub(super) fn action_prefix(
    origin: Option<&super::origin::Origin>,
    inputs: Option<super::CapturedInputs>,
    worker: bool,
) -> &'static str {
    return_if!(worker => "exact_worker_");
    origin
        .map(super::origin::Origin::view_prefix)
        .or_else(|| inputs.map(super::CapturedInputs::prefix))
        .unwrap_or("exact_session_")
}

pub(crate) fn for_plan(
    app: &Path,
    manifest: &Value,
    plan: &exact_plan::Plan,
) -> Result<Patterns, String> {
    let patterns = Patterns::read(app, manifest)?;
    reject_if!(!patterns.cues.is_empty()
            && !exact_apple_stamp::gesture::has_cue_source(plan)
            && super::publication::worlds(manifest)?.is_empty() =>
            "apple.haptics needs a haptic action, press cue, gesture or game world to play its cues".into());
    Ok(patterns)
}

pub(super) fn link_press(
    plan: &exact_plan::Plan,
    universal: bool,
    swift: &mut String,
    sources: &mut Vec<std::path::PathBuf>,
) -> bool {
    if universal || crate::selection::press_haptics(plan) {
        sources.push(crate::root().join("apple/haptics/PressFeedback.swift"));
        swift.push_str("@MainActor func bindPressFeedback(_ host: SessionView, _ id: UInt32) { host.syncPressFeedback(id) }\n");
        true
    } else {
        swift.push_str("@MainActor @inline(__always) func bindPressFeedback(_ host: SessionView, _ id: UInt32) {}\n");
        false
    }
}

pub(super) fn link(
    patterns: &Patterns,
    stock: bool,
    actions: Option<&str>,
    native_cues: bool,
    header: &mut String,
    swift: &mut String,
    sources: &mut Vec<std::path::PathBuf>,
) {
    use std::fmt::Write;
    return_if!(actions.is_none() && !native_cues);
    let dir = crate::root().join("apple/haptics");
    sources.push(dir.join("HapticFeedback.swift"));
    if let Some(prefix) = actions {
        sources.push(dir.join("HapticCommands.swift"));
        writeln!(
            header,
            "void {prefix}take_haptics(void *, void *, void (*)(void *, uint8_t));"
        )
        .unwrap();
        writeln!(swift, "let takeHapticCommands = {prefix}take_haptics").unwrap();
    }
    swift.push_str("enum HapticCue: UInt8 {\n");
    for kind in exact_plan::HAPTIC_KINDS {
        swift.push_str("  case ");
        write_swift_name(swift, kind);
        swift.push('\n');
    }
    swift.push_str("}\n");
    if stock {
        sources.push(dir.join("PatternPlayback.swift"));
        sources.push(dir.join("StockPatterns.swift"));
        let keys = exact_plan::HAPTIC_KINDS.map(|kind| {
            if kind == "impact" {
                "impact-medium"
            } else {
                kind
            }
        });
        writeln!(
            swift,
            "extension HapticCue {{ var patternKey: String {{ {keys:?}[Int(rawValue)] }} }}"
        )
        .unwrap();
        return;
    }
    swift.push_str("@MainActor struct LinkedHapticPatterns {\n");
    if patterns.cues.is_empty() {
        swift.push_str("  var isSupported: Bool { false }\n  func stop() {}\n  func play(_ cue: HapticCue, fallback: () -> Void) { fallback() }\n}\n");
        return;
    }
    sources.push(dir.join("PatternPlayback.swift"));
    writeln!(
        swift,
        "  private let player = PatternPlayback(includesAudio: {})",
        patterns.audio
    )
    .unwrap();
    swift.push_str(
        r#"  var isSupported: Bool { player.isSupported }
  func stop() { player.stop() }
  func play(_ cue: HapticCue, fallback: @escaping @MainActor () -> Void) {
    switch cue {
"#,
    );
    for (kind, file) in &patterns.cues {
        swift.push_str("    case .");
        if kind == "impact-medium" {
            swift.push_str("impact, .impactMedium");
        } else {
            write_swift_name(swift, kind);
        }
        writeln!(swift, ": player.play({file:?}, fallback: fallback)").unwrap();
    }
    if patterns.cues.len() + 1 < exact_plan::HAPTIC_KINDS.len() {
        swift.push_str("    default: player.play(nil, fallback: fallback)\n");
    }
    swift.push_str("    }\n  }\n}\n");
}

fn write_swift_name(out: &mut String, kind: &str) {
    let mut parts = kind.split('-');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for part in parts {
        if let Some(&head) = part.as_bytes().first() {
            out.push(head.to_ascii_uppercase() as char);
            out.push_str(&part[1..]);
        }
    }
}

#[cfg(test)]
#[path = "haptics_tests.rs"]
mod tests;
