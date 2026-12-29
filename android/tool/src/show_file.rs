//! What `showFile` can open in an Android app (LLP 1069.012).
use crate::hybrid_verify::app_config;
use exact_plan::Plan;
use std::path::Path;

/// The key that `exact check` points at in the source.
pub const SHOW_FILE: &str = "command.showFile";

/// The folders whose files the app can show. Shared by the check and the APK. `None` for an app
/// that shows nothing.
pub fn show_file(plan: &Plan, app: &Path) -> Result<Option<Vec<String>>, String> {
    if !exact_core_plan::show_file_required(plan) {
        return Ok(None);
    }
    contract::file_commands::show_file(plan, &app_config(app)?).map(Some)
}
