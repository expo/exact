//! Compile an app's Apple cue bindings and stage just the referenced bundle resources.

mod ahap;
use crate::{fs_confined, gesture::needs_gesture_bridge, kinds::control_kind};
use exact_core_plan::node_bindings;
use exact_plan::Plan;
use exact_schema::{ControlKind, NodeType};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) const BINDINGS: &str = "/apple/haptics";

#[derive(Debug, Default)]
pub struct Patterns {
    pub cues: BTreeMap<String, String>,
    pub(crate) files: BTreeMap<String, Vec<u8>>,
    pub audio: bool,
}

pub fn cue_key(kind: &str) -> &str {
    match kind {
        "impact" => "impact-medium",
        _ => kind,
    }
}

pub fn has_cue_source(plan: &Plan) -> bool {
    exact_core_plan::haptic_commands_required(plan)
        || press_haptics(plan)
        || needs_gesture_bridge(plan)
}

pub fn press_haptics(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| {
        node_bindings(plan, &node).any(|b| exact_core_plan::active_press_cue(plan, &b))
            && (matches!(
                NodeType::from_wire(node.node_type),
                Some(NodeType::TextInput | NodeType::Pressable)
            ) || (node.node_type == NodeType::Control as u8
                && matches!(
                    control_kind(plan, &node),
                    Some(ControlKind::Button | ControlKind::Select)
                ))
                || exact_core_plan::has_press_action(plan, &node))
    })
}

impl Patterns {
    pub fn read(app: &Path, manifest: &Value) -> Result<Self, String> {
        let mut patterns = Self::default();
        let Some(bindings) = manifest.pointer(BINDINGS) else {
            return Ok(patterns);
        };
        for (kind, path) in bindings
            .as_object()
            .ok_or("apple.haptics must map cues to AHAP paths")?
        {
            reject_if!(!exact_plan::HAPTIC_KINDS.contains(&kind.as_str()) =>
                "apple.haptics.{kind:.64}: choose a cue from {}",
                exact_plan::HAPTIC_KINDS.join(", "));
            let file = path
                .as_str()
                .filter(|p| p.ends_with(".ahap"))
                .ok_or_else(|| format!("apple.haptics.{kind}: use a .ahap file under haptics/"))?;
            crate::plist::validate_plist_xml_string(&format!("apple.haptics.{kind}"), file)?;
            let cue = cue_key(kind);
            reject_if!(patterns.cues.insert(cue.into(), file.into()).is_some() =>
                "apple.haptics: impact and impact-medium name the same cue; bind it once");
            let bytes = resource(app, file).map_err(|e| format!("apple.haptics.{kind}: {e}"))?;
            let validated = ahap::validate(&bytes)
                .map_err(|e| format!("apple.haptics.{kind} ({file}): {e}"))?;
            patterns.audio |= validated.audio;
            for audio in validated.waveforms {
                let data = resource(app, &audio)
                    .map_err(|e| format!("apple.haptics.{kind} ({file}) EventWaveformPath: {e}"))?;
                patterns.files.insert(audio, data);
            }
            patterns.files.insert(file.into(), bytes);
        }
        Ok(patterns)
    }

    pub fn stage(&self, bundle: &Path) -> Result<(), String> {
        let dir = bundle.join("haptics");
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
        for (name, bytes) in &self.files {
            fs_confined::write_file_mode(&bundle.join(name), bytes, false)
                .map_err(|e| format!("cannot stage {name}: {e}"))?;
        }
        Ok(())
    }
}

// Both paths are bundle-relative. A symlink at any depth could import undeclared files.
fn resource(app: &Path, name: &str) -> Result<Vec<u8>, String> {
    reject_if!(!name.starts_with("haptics/")
        || name.ends_with('/')
        || name.ends_with("/.")
        || name.contains(['\\', ':'])
        || name.chars().any(char::is_control) =>
        format!("use a relative path under haptics/ for {name:?}"));
    fs_confined::join_confined(app, Path::new(name))
        .and_then(|file| fs_confined::read_no_follow(&file))
        .map_err(|e| format!("check {name:?} under haptics/: {e}"))
}
