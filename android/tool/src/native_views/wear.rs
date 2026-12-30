//! Background Wear OS data changes for one path declared by the app.
use super::{libraries::Libraries, write, Result};
use exact_module_schema::android::Component;
use std::path::Path;

pub(super) const LIBRARY: &str = "com.google.android.gms:play-services-wearable";
pub(super) const BASE: &str = "dev.exact.wear.WearDataService";
const FILTER: &str =
    r#"<intent-filter><action android:name="com.google.android.gms.wearable.DATA_CHANGED"/>"#;

pub(super) struct Listener {
    name: String,
    path: String,
}

pub(super) fn declared(app: &Path, config: &serde_json::Value) -> Result<Option<Listener>> {
    if config["host"]["android"]["wearableListenerService"].is_null() {
        return Ok(None);
    }
    let manifest = crate::hybrid_verify::app_manifest(app)?;
    let row = &manifest.json["host"]["android"]["wearableListenerService"];
    Ok(Some(Listener {
        name: row["name"].as_str().unwrap().into(),
        path: row["path"].as_str().unwrap().into(),
    }))
}

pub(super) fn is_listener(component: &Component) -> bool {
    component
        .filters
        .iter()
        .any(|filter| filter.starts_with(FILTER))
}

impl Listener {
    pub(super) fn check(&self, libraries: &mut Libraries) {
        if !libraries.has_wear_library {
            libraries.refusals.push(format!(
                "host.android.wearableListenerService names {}. Add {LIBRARY} to the SDK of a linked Android module or supply its AARs beside the module's Kotlin.",
                self.name
            ));
        }
    }

    pub(super) fn stage(self, dir: &Path, libraries: &mut Libraries) -> Result<()> {
        self.check(libraries);
        write(
            dir,
            "WearDataService.kt",
            include_str!("WearDataService.kt"),
        )?;
        let path = self.path;
        let filter = format!(
            r#"{FILTER}<data android:scheme="wear" android:host="*" android:path="{path}"/></intent-filter>"#
        );
        libraries.declare(Component {
            element: "service".into(),
            name: self.name,
            attributes: [("exported".into(), "true".into())].into(),
            metadata: Default::default(),
            properties: Default::default(),
            filters: vec![filter],
        });
        Ok(())
    }
}
