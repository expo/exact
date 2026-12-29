use crate::hybrid_verify::app_config;
use exact_plan::Plan;
use exact_surface_build::capture::{check, CaptureRefusal, Drawing};
use std::path::Path;

pub fn canvas_capture(plan: &Plan, app: &Path) -> Result<Option<Vec<String>>, CaptureRefusal> {
    if !exact_core_plan::uses_canvas_capture(plan) {
        return Ok(None);
    }
    let config = app_config(app).map_err(|message| CaptureRefusal {
        key: "command.captureScreenshot",
        message,
    })?;
    check(plan, &config, Drawing::Children)
}
