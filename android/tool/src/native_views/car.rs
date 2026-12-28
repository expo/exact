//! The Car App Library service that `host.android.carAppService` declares.

use super::{libraries::Libraries, write, Result};
use contract::CarAppService;
use exact_module_schema::{android::Component, BundleContribution};
use std::path::Path;

const ACTION: &str = "androidx.car.app.CarAppService";
/// The host's class that the app's service extends.
pub(super) const BASE: &str = "dev.exact.car.PoiCarAppService";
const SOURCE: &str = include_str!("PoiCarAppService.kt");
pub(super) const FILE: &str = "res/xml/automotive_app_desc.xml";
pub(super) const LIBRARY: &str = "androidx.car.app:app";

/// `config` is app.json as it stands. Only an app with this key has the whole file checked here.
pub(super) fn declared(app: &Path, config: &serde_json::Value) -> Result<Option<CarAppService>> {
    if config["host"]["android"]["carAppService"].is_null() {
        return Ok(None);
    }
    let manifest = crate::hybrid_verify::app_manifest(app)?;
    Ok(manifest.car_app_service())
}

/// Whether `component` is the service of this key. No other service is exported without a
/// permission.
pub(super) fn is_service(component: &Component) -> bool {
    component.element == "service"
        && component
            .attributes
            .get("exported")
            .is_some_and(|v| v == "true")
        && !component.attributes.contains_key("permission")
}

pub(super) fn check(car: &CarAppService, libraries: &mut Libraries) {
    if !libraries.has_car_library {
        libraries.refusals.push(format!(
            "host.android.carAppService names {} and no module of the app has the Car App Library. Add {LIBRARY}-projected to modules/<slug>/android/SDK, or the AARs of its lockfile to modules/<slug>/android, in the module that has this class. Import a call or a view of that module in the app.",
            car.name
        ));
    }
}

/// Write the base class and declare the service.
pub(super) fn stage(car: &CarAppService, dir: &Path, libraries: &mut Libraries) -> Result<()> {
    check(car, libraries);
    write(dir, "PoiCarAppService.kt", SOURCE)?;
    let filter = format!(
        r#"<intent-filter><action android:name="{ACTION}"/><category android:name="androidx.car.app.category.{}"/></intent-filter>"#,
        car.category
    );
    libraries.declare(Component {
        element: "service".into(),
        name: car.name.clone(),
        attributes: [("exported".into(), "true".into())].into(),
        metadata: Default::default(),
        properties: Default::default(),
        filters: vec![filter],
    });
    Ok(())
}

/// The permission of the car host for the templates that draw a map.
pub(super) fn permission(car: &CarAppService) -> Option<String> {
    let templates = match car.category.as_str() {
        "POI" => "MAP_TEMPLATES",
        "NAVIGATION" => "NAVIGATION_TEMPLATES",
        _ => return None,
    };
    Some(format!("androidx.car.app.{templates}"))
}

/// Write the descriptor into the app's small resources and return the rows that name it and the
/// lowest car API level.
pub(super) fn metadata(car: &CarAppService, resources: &Path) -> Result<BundleContribution> {
    let folder = resources.join("xml");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let descriptor = r#"<automotiveApp><uses name="template"/></automotiveApp>"#;
    write(&folder, "automotive_app_desc.xml", descriptor)?;
    Ok(BundleContribution::AndroidManifestFragment {
        path: "app.json".into(),
        xml: format!(
            r#"<manifest><application><meta-data android:name="com.google.android.gms.car.application" android:resource="@xml/automotive_app_desc"/><meta-data android:name="androidx.car.app.minCarApiLevel" android:value="{}"/></application></manifest>"#,
            car.min_api_level
        ),
    })
}
