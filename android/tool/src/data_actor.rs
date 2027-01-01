//! The sources of `dataActor` that a development APK keeps in one module of app.ts (LLP 1192 D1).
use crate::Result;
use std::collections::HashSet;
use std::path::Path;

/// The Kotlin side of the kept module.
const NATIVE: &str = "exact.android.DataActorNative";
const STUB: &str = "exact.android.DataActorStubKt";
const EXPORTS: [&str; 3] = [
    "Java_exact_android_DataActorNative_addresses",
    "Java_exact_android_DataActorNative_install",
    "Java_exact_android_DataActorNative_wake",
];

/// The sources that share the module, after the refusal of an APK that cannot keep it.
pub fn sources(app: &Path, development: bool) -> Result<Vec<String>> {
    let manifest = contract::Manifest::read(app)?;
    let sources = manifest.data_actor();
    if sources.is_empty() {
        return Ok(sources);
    }
    manifest.admit_data_actor(true, development)?;
    let delivery = contract::delivery_file(app);
    let beside = if manifest.json.get("auth").is_some() {
        "`auth`".into()
    } else if let Some(file) = exact_library_build::file(app) {
        format!(
            "`{}`",
            file.file_name().unwrap_or_default().to_string_lossy()
        )
    } else if manifest.json.pointer("/rust/module").is_some() {
        "`rust.module`".into()
    } else if delivery.is_file() {
        format!("`{}`", delivery.file_name().unwrap().to_string_lossy())
    } else if !app.join("app.ts").is_file() {
        return Err("`dataActor` in app.json shares the state of app.ts. Add app.ts, or remove `dataActor`.".into());
    } else {
        return Ok(sources);
    };
    Err(format!("An Android app cannot use {beside} with `dataActor` yet. Remove one of the two. `dataActor` is in app.json."))
}

/// The host's worker is in a development APK whose app.json lists sources for it, and in no other.
/// `listed` is unknown without the app's folder.
pub(crate) fn check(
    listed: Option<bool>,
    host_dev: bool,
    dex: &HashSet<String>,
    exports: &HashSet<&str>,
) -> Result<bool> {
    let packed = dex.contains(NATIVE);
    reject_if!(dex.contains(STUB) => "DEX leaked compile-only {STUB}");
    reject_if!(packed && !host_dev =>
        "Only a development APK keeps the module of dataActor. Remove {NATIVE} from DEX");
    reject_if!(listed.is_some_and(|listed| listed != packed) =>
        "{NATIVE} in DEX disagrees with the dataActor of app.json. Rebuild the APK.");
    for export in EXPORTS {
        reject_if!(exports.contains(export) != packed =>
            "{NATIVE} and the JNI export {export} must ship together. Rebuild the APK.");
    }
    Ok(packed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        dir
    }

    const LISTED: &str = r#"{"app":{"id":"com.example.notes","name":"Notes"},"dataActor":{"scope":"session-reset","sources":["notes","save"]}}"#;

    #[test]
    fn only_a_development_apk_keeps_the_sources() {
        let notes = app(&[("app.json", LISTED), ("app.ts", "")]);
        assert_eq!(sources(notes.path(), true).unwrap(), ["notes", "save"]);
        let why = sources(notes.path(), false).unwrap_err();
        assert!(
            why.contains("dataActor") && why.contains("Release"),
            "{why}"
        );
        let plain = r#"{"app":{"id":"com.example.notes","name":"Notes"}}"#;
        let plain = app(&[("app.json", plain)]);
        assert!(sources(plain.path(), false).unwrap().is_empty());
    }

    #[test]
    fn what_cannot_share_the_apk_is_named() {
        let code = app(&[("app.json", LISTED), ("app.ts", ""), ("app.rs", "")]);
        let why = sources(code.path(), true).unwrap_err();
        assert!(why.contains("`app.rs` with `dataActor`"), "{why}");
        let signed = app(&[
            ("app.json", LISTED),
            ("app.ts", ""),
            ("delivery.json", "{}"),
        ]);
        let why = sources(signed.path(), true).unwrap_err();
        assert!(why.contains("`delivery.json` with `dataActor`"), "{why}");
        let bare = app(&[("app.json", LISTED)]);
        assert!(sources(bare.path(), true)
            .unwrap_err()
            .contains("Add app.ts"));
    }

    #[test]
    fn the_apk_agrees_with_app_json() {
        let dex = HashSet::from([NATIVE.to_owned()]);
        let exports = HashSet::from(EXPORTS);
        let none = (HashSet::new(), HashSet::new());
        assert_eq!(check(Some(true), true, &dex, &exports), Ok(true));
        assert_eq!(check(Some(false), false, &none.0, &none.1), Ok(false));
        assert!(check(Some(true), false, &dex, &exports).is_err());
        assert!(check(Some(false), true, &dex, &exports).is_err());
        assert!(check(Some(true), true, &none.0, &none.1).is_err());
        assert!(check(None, true, &dex, &none.1).is_err());
    }
}
