//! Translated labels for a whole page, a client shell and a page with linked views.
use serde_json::json;
use std::{fs, path::Path};

/// Both views must repay the transactional loader.
pub(super) fn linked() -> String {
    let prices = "        text item.price.toString()\n".repeat(50);
    super::split().replace(
        "        text item.name",
        &format!("{prices}        text item.name"),
    )
}

pub(super) fn translate(app: &Path, source: &str) -> String {
    let strings = app.join("strings");
    fs::create_dir(&strings).unwrap();
    for (tag, label) in [("en", "English label"), ("de", "Deutscher Text")] {
        fs::write(
            strings.join(format!("{tag}.json")),
            json!({"label":label}).to_string(),
        )
        .unwrap();
    }
    source
        .replace(
            "  action follow",
            "  action choose(tag: string):\n    setLocale(tag)\n  action follow",
        )
        .replace(
            "        text item.name testId=",
            r#"        text t("label") testId="label"
        button "English" press=choose("en")
        button "Deutsch" press=choose("de")
        text item.name testId="#,
        )
}
