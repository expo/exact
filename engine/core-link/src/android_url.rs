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
    if origin
        || plan
            .nodes
            .iter()
            .any(|node| node.node_type == NodeType::Canvas as u8)
        || manifest["worlds"]
            .as_object()
            .is_some_and(|worlds| !worlds.is_empty())
    {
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

#[test]
fn origins_cannot_request_the_hybrid_url_bridge() {
    let plan = contract::compile(
        "component App:\n  action go:\n    openURL(\"app-settings:\")\n  view:\n    button press=go:\n      text \"Settings\"\n",
    ).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/hello");
    assert_eq!(android_open_url(&plan, &app, false).unwrap(), Some(vec![]));
    assert_eq!(
        android_open_url(&plan, &app, true).unwrap_err().0,
        "command.openURL"
    );
}
