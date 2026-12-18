use exact_kernel_style::generated::NodeType;
use exact_plan::Plan;
use std::path::Path;

/// Shared by Android check and APK staging. Only the standalone hybrid Activity
/// drains URL commands. A selected plan can have zero additional grants.
pub fn android_open_url(
    plan: &Plan,
    app: &Path,
    origin: bool,
) -> Result<Option<Vec<String>>, (&'static str, String)> {
    if exact_core_plan::any_command(plan, |name, n| name == "openURL" && n == 2) {
        return Err((
            "command.openURL.reply",
            "Android cannot report whether openURL(url, id) opened. Call openURL(url).".into(),
        ));
    }
    if !exact_core_plan::open_url_required(plan) {
        return Ok(None);
    }
    let key = "command.openURL";
    let manifest = match std::fs::read(app.join("app.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| (key, format!("app.json: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Value::Null,
        Err(e) => return Err((key, format!("app.json: {e}"))),
    };
    let canvas = NodeType::Canvas as u8;
    let worlds = manifest["worlds"]
        .as_object()
        .is_some_and(|w| !w.is_empty());
    if origin || worlds || plan.nodes.iter().any(|node| node.node_type == canvas) {
        return Err((
            key,
            "openURL requires the standalone Android hybrid host.".into(),
        ));
    }
    let mut grants = Vec::new();
    if let Some(schemes) = manifest.pointer("/open_url/schemes") {
        let invalid = || {
            (
                key,
                "Declare open_url.schemes as an array of URL schemes in app.json.".into(),
            )
        };
        for value in schemes.as_array().ok_or_else(invalid)? {
            let scheme = value.as_str().ok_or_else(invalid)?;
            if !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                || !scheme
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            {
                return Err(invalid());
            }
            grants.push(scheme.to_ascii_lowercase());
        }
    }
    Ok(Some(grants))
}
