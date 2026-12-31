//! What a native host makes of `share_target` in `app.json` (LLP 1172.016 E10).

use exact_core_route::{canonical_url, encode_uri_component, route_table};
use serde_json::Value;

const PARTS: [&str; 3] = ["url", "title", "text"];

/// What `host` leaves out of `share_target`. The web publisher and the iOS build report their own.
pub fn unused_share_target(manifest: &Value, host: &str) -> Option<String> {
    let target = manifest.get("share_target")?;
    match host {
        "ios" | "preview" | "web" => None,
        "android" if target.get("handle").is_some() => Some(format!(
            "`share_target.handle` in app.json has no effect on android. The shared text opens {}.",
            target["action"].as_str().unwrap_or("the action route")
        )),
        "android" if target["params"].get("files").is_some() => {
            Some("`share_target.params.files` in app.json has no effect on android. The app receives links and text.".into())
        }
        "android" => None,
        _ => Some(format!("`share_target` in app.json has no effect on {host}.")),
    }
}

/// The route that a share opens on Android: the action, then `name=part` for each query parameter,
/// separated by `;`. ShareTarget.kt puts the shared values in the place of the parts.
pub fn android_share_target(
    plan: &exact_plan::Plan,
    manifest: &Value,
) -> Result<Option<String>, String> {
    let Some(target) = manifest.get("share_target") else {
        return Ok(None);
    };
    if target["claim"] == "acknowledged" {
        return Err("Remove share_target.claim to build for Android. A share opens the action route there without an inbox that could give it again, so one that the app fails to save would be lost.".into());
    }
    let action = target["action"].as_str().unwrap_or_default();
    // The manifest of the APK holds the path as it is written here.
    if !action.starts_with('/')
        || action.starts_with("//")
        || action.contains(|c: char| c.is_control() || "?#\\&<>\"'$".contains(c))
        || route_table(plan).matches_pattern(action).is_none()
    {
        return Err(format!("Set share_target.action to the path of a declared route, without a query, a fragment, quotes or any of \\ & < > $. {action:?} is none."));
    }
    let mut query = Vec::new();
    for part in PARTS {
        let Some(name) = target["params"][part].as_str().filter(|n| !n.is_empty()) else {
            continue;
        };
        let encoded = encode_uri_component(name);
        if query.iter().any(|(other, _)| *other == encoded) {
            return Err(
                "Use a different query parameter for each name in share_target.params.".into(),
            );
        }
        canonical_url(plan, Some(&format!("{action}?{encoded}=a%2Bb"))).map_err(|e| {
            format!("share_target.params.{part} needs the query parameter {name:?} on {action}. Read searchParam(top(nav), {name:?}) on that route, or remove {part} from params. {e}")
        })?;
        query.push((encoded, part));
    }
    if query.is_empty() {
        return Err("Name a title, text or url field in share_target.params.".into());
    }
    let query: Vec<_> = query
        .iter()
        .map(|(n, part)| format!("{n}={part}"))
        .collect();
    Ok(Some(format!("{action}?{}", query.join(";"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn target(target: Value) -> Result<Option<String>, String> {
        let plan = crate::compile(
            r#"routes nav:
  home "/"
  inbox "/inbox"
component App:
  view:
    main:
      text searchParam(top(nav), "link")
      text searchParam(top(nav), "a title")
"#,
        );
        android_share_target(&plan.unwrap(), &json!({ "share_target": target }))
    }

    #[test]
    fn a_share_names_the_action_and_each_query_parameter() {
        let params = json!({"title": "a title", "url": "link"});
        assert_eq!(
            target(json!({"action": "/inbox", "params": params, "handle": "read"})),
            Ok(Some("/inbox?link=url;a%20title=title".into()))
        );
    }

    #[test]
    fn a_share_that_would_be_lost_is_refused() {
        let url = json!({"url": "link"});
        for (share, why) in [
            (json!({"action": "/none", "params": url}), "declared route"),
            (
                json!({"action": "/inbox?a=b", "params": url}),
                "without a query",
            ),
            (
                json!({"action": "/inbox", "params": {"text": "note"}}),
                "searchParam",
            ),
            (
                json!({"action": "/inbox", "params": {"files": []}}),
                "Name a title",
            ),
            (
                json!({"action": "/inbox", "params": {"url": "link", "text": "link"}}),
                "different query parameter",
            ),
            (
                json!({"action": "/inbox", "params": url, "claim": "acknowledged"}),
                "share_target.claim",
            ),
        ] {
            let error = target(share).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
    }
}
