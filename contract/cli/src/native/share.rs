//! What a native host makes of `share_target` in `app.json` (LLP 1172.016 E10).

/// The note of a host that builds the app without its `share_target`. The web publisher and the
/// iOS build report what they leave out themselves.
pub fn unused_share_target(manifest: &serde_json::Value, host: &str) -> Option<String> {
    manifest
        .get("share_target")
        .filter(|_| !matches!(host, "ios" | "preview" | "web"))?;
    Some(format!(
        "`share_target` in app.json has no effect on {host}."
    ))
}
