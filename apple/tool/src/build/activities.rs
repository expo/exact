//! Link ActivityKit into an app with `live_activities` (LLP 1126.001 WP9).
use super::core_product::Selected;
use crate::{Failure, Result};
use contract::snapshot::{self, Declaration};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::path::Path;

const HEADER: &str = "\
int32_t exact_session_activities(void *, const uint8_t *, size_t);
bool exact_session_activity_sends(void *, const uint8_t **, size_t *);
bool exact_session_activity_answer(void *, uint64_t, bool, const uint8_t *, size_t);
";

/// What starts an activity of each entry, and whether a push may start it.
fn entries(app: &Path, manifest: &contract::Manifest) -> Result<Vec<(Value, bool)>> {
    let entries = snapshot::compile_entries(app, manifest)
        .map_err(|errors| Failure::check(contract::format_compile_errors(&errors)))?;
    Ok(entries
        .iter()
        .filter_map(|(kind, entry)| {
            let Declaration::Activity(activity) = &entry.declaration else {
                return None;
            };
            let attributes = json!({
                "kind": kind,
                "generation": format!("{:x}", Sha256::digest(entry.plan.encode())),
                "shape": snapshot::shape_digest(&entry.plan),
            });
            Some((attributes, activity.push))
        })
        .collect())
}

impl Selected {
    /// Link ActivityKit where the plan uses an activity and app.json declares one.
    pub(super) fn emit_activities(
        &mut self,
        selected: bool,
        app: &Path,
        manifest: &contract::Manifest,
        (header, registry): (&mut String, &mut String),
    ) -> Result<()> {
        return_if!(!selected && !self.config.uikit.activities => Ok(()));
        let declared = manifest.live_activities()?;
        return_if!(declared.is_empty() => Ok(()));
        header.push_str(HEADER);
        let entries = entries(app, manifest)?;
        let all: Vec<_> = entries.iter().map(|(entry, _)| entry).collect();
        let pushed: Vec<_> = entries.iter().filter(|(_, push)| *push).collect();
        let pushed: Vec<_> = pushed.into_iter().map(|(entry, _)| entry).collect();
        for (name, entries) in [("activityEntries", all), ("pushStartEntries", pushed)] {
            writeln!(registry, "let {name} = {:?}", json!(entries).to_string()).unwrap();
        }
        registry.push_str(include_str!("../../../activities/Attributes.swift"));
        registry.push_str(include_str!("../../../activities/Activities.swift"));
        let mut pushed = declared.iter().filter(|activity| activity.push);
        let frequent = pushed.clone().any(|activity| activity.frequent);
        self.packages
            .show_activities(pushed.next().is_some(), frequent);
        Ok(())
    }
}

#[cfg(test)]
#[path = "activities_tests.rs"]
mod tests;
