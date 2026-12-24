//! App navigation receives a separate VIEW filter for every validated custom scheme.
use crate::{verify::quoted, Result};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const DOCUMENT: &str = "exact.android.ExactDocumentActivity";

pub(super) fn literal(s: &str) -> Result<String> {
    serde_json::to_string(s)
        .map(|quoted| quoted.replace('$', "\\$"))
        .map_err(|e| e.to_string())
}

/// Check the routes and report whether new windows need a separate document activity.
pub(crate) fn validate(plan: &exact_plan::Plan, routes: &BTreeMap<String, String>) -> Result<bool> {
    for (scheme, template) in routes {
        // The activity percent-encodes the complete external URI before opening the app URL.
        let url = template.replace("%s", &format!("{scheme}%3A%2F%2Fexample%2Fitem%3Fx%3D1"));
        exact_core_route::canonical_url(plan, Some(&url)).map_err(|e| {
            format!("app.json protocol_handlers: {scheme} cannot open {template}: {e}. Declare the destination route and its query parameters in the app.")
        })?;
    }
    Ok(!routes.is_empty()
        && (!plan.route_windows.is_empty()
            || exact_core_link::plan_uses_open_window(plan)
            || exact_core_plan::native_tables::plan_uses_android_window_links(plan)))
}

pub(super) fn stage(
    dir: &Path,
    manifest: String,
    routes: &BTreeMap<String, String>,
    document: bool,
) -> Result<String> {
    if routes.is_empty() {
        return Ok(manifest);
    }
    let mut kotlin = String::from("package exact.android\n\ninternal fun exactProtocolTemplate(scheme: String): String? = when (scheme) {\n");
    let mut filters = String::new();
    for (scheme, url) in routes {
        kotlin.push_str(&format!("    {} -> {}\n", literal(scheme)?, literal(url)?));
        filters.push_str(&format!(
            r#"            <intent-filter>
                <action android:name="android.intent.action.VIEW" />
                <category android:name="android.intent.category.DEFAULT" />
                <category android:name="android.intent.category.BROWSABLE" />
                <data android:scheme="{scheme}" />
            </intent-filter>
"#
        ));
    }
    kotlin.push_str("    else -> null\n}\n");
    super::write(dir, "ExactProtocol.kt", &kotlin)?;
    let missing = "Android protocol handlers require one launch activity";
    let (start, activity) = manifest.split_once("<activity").ok_or(missing)?;
    let (body, end) = activity.split_once("        </activity>").ok_or(missing)?;
    if end.contains("<activity") {
        return Err(missing.into());
    }
    let mut xml = format!(
        "{start}<activity android:launchMode=\"singleTop\"{body}{filters}        </activity>"
    );
    if document {
        // Share the launcher's orientation, resize and configuration rules, without its filters.
        let (attrs, _) = body.split_once('>').ok_or(missing)?;
        let attrs = attrs
            .replace(crate::hybrid_verify::HYBRID_ACTIVITY, DOCUMENT)
            .replace(r#"android:exported="true""#, r#"android:exported="false""#);
        xml.push_str(&format!("\n        <activity{attrs} />"));
        super::write(dir, "document-activity", "")?;
    }
    xml.push_str(end);
    Ok(xml)
}

// The pinned aapt2 emits direct filter children indented by four spaces and
// platform attributes by another two. Each child must have just one attribute.
fn child<'a>(element: &'a str, attribute: &'a str) -> Option<(&'a str, &'a str)> {
    let tag = element
        .strip_prefix("                  E: ")?
        .split_once(' ')?
        .0;
    let attr = attribute
        .strip_prefix("                    A: http://schemas.android.com/apk/res/android:")?;
    let field = if tag == "data" {
        "scheme(0x01010027)="
    } else {
        "name(0x01010003)="
    };
    Some((tag, quoted(attr.strip_prefix(field)?)?))
}

pub(crate) fn verify(
    tree: &str,
    activity: &str,
    mut routes: BTreeMap<String, String>,
    document: bool,
) -> Result<()> {
    const ACTIVITY: &str = "          E: activity ";
    let invalid = "unexpected Android protocol intent filter in packaged manifest";
    let named = |section: &str, expected: &str| {
        matches!(crate::verify::attribute(section, ACTIVITY, "name(0x01010003)").as_deref(),
            Some([name]) if quoted(name) == Some(expected))
    };
    let launcher = if document {
        let (offset, _) = tree
            .match_indices(ACTIVITY)
            .nth(1)
            .ok_or("missing Android protocol document activity")?;
        let (first, second) = tree.split_at(offset);
        let (primary, secondary) = if named(first, DOCUMENT) {
            (second, first)
        } else {
            (first, second)
        };
        let attr = |key| crate::verify::attribute(secondary, ACTIVITY, key);
        if !named(secondary, DOCUMENT)
            || attr("exported(0x01010010)").as_deref() != Some(&["false"])
            || !matches!(attr("launchMode(0x0101001d)").as_deref(), Some([] | ["0"]))
        {
            bail!("Android protocol windows require a private {DOCUMENT} with the standard launch mode");
        }
        for key in [
            "screenOrientation(0x0101001e)",
            "configChanges(0x0101001f)",
            "windowSoftInputMode(0x0101022b)",
            "resizeableActivity(0x010104f6)",
        ] {
            if attr(key) != crate::verify::attribute(primary, ACTIVITY, key) {
                bail!(
                    "Android protocol windows require the same {key} on {DOCUMENT} and {activity}"
                );
            }
        }
        primary
    } else {
        tree
    };
    if !routes.is_empty() {
        let attribute = |key| crate::verify::attribute(launcher, ACTIVITY, key);
        if !named(launcher, activity)
            || attribute("exported(0x01010010)").as_deref() != Some(&["true"])
        {
            bail!("Android protocol filters require the exported launch activity");
        }
        if attribute("launchMode(0x0101001d)").as_deref() != Some(&["1"]) {
            bail!("Set android:launchMode=\"singleTop\" on {activity} for protocol links");
        }
    }

    let mut lines = tree.lines().peekable();
    let mut in_launcher = false;
    while let Some(line) = lines.next() {
        let element = line.trim_start();
        if element.starts_with("E: ") && line.len() - element.len() <= 10 {
            in_launcher = line.starts_with(ACTIVITY);
        } else if let Some(value) = line.strip_prefix(
            "            A: http://schemas.android.com/apk/res/android:name(0x01010003)=",
        ) {
            in_launcher &= quoted(value) == Some(activity);
        }
        if !element.starts_with("E: intent-filter ") {
            continue;
        }
        if !in_launcher || !line.starts_with("              E: intent-filter ") {
            return Err(invalid.into());
        }
        let mut tags = Vec::new();
        while let Some(row) = lines.next_if(|row| row.starts_with("               ")) {
            let attribute = lines.next().ok_or(invalid)?;
            tags.push(child(row, attribute).ok_or(invalid)?);
        }
        match tags.as_slice() {
            [("action", "android.intent.action.MAIN"), ("category", "android.intent.category.LAUNCHER")] => {
                ()
            }
            [("action", "android.intent.action.VIEW"), ("category", "android.intent.category.DEFAULT"), ("category", "android.intent.category.BROWSABLE"), ("data", scheme)]
                if routes.remove(*scheme).is_some() =>
            {
                ()
            }
            _ => return Err(invalid.into()),
        }
    }
    if let Some(scheme) = routes.keys().next() {
        bail!("packaged Android manifest lacks protocol {scheme}");
    }
    Ok(())
}

#[test]
fn seeded_kotlin_template_literal_escapes_quoted_interpolation() {
    assert_eq!(
        literal(r#"/next?label="$value"&path=\x&url=%s"#).unwrap(),
        r#""/next?label=\"\$value\"&path=\\x&url=%s""#
    );
}
