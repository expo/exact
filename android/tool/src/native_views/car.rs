//! The Car App Library service that `host.android.carAppService` declares.

use super::{libraries::Libraries, write, Result};
use contract::CarAppService;
use exact_module_schema::{android::Component, BundleContribution};
use std::path::Path;

const APPLICATION: &str = "com.google.android.gms.car.application";
const LEVEL: &str = "androidx.car.app.minCarApiLevel";
const MAP: &str = "androidx.car.app.MAP_TEMPLATES";
const NAVIGATION: &str = "androidx.car.app.NAVIGATION_TEMPLATES";
const ACTION: &str = "androidx.car.app.CarAppService";
/// The host's class that the app's service extends.
pub(super) const BASE: &str = "dev.exact.car.PoiCarAppService";
const SOURCE: &str = include_str!("PoiCarAppService.kt");
pub(crate) const FILE: &str = "res/xml/automotive_app_desc.xml";
pub(super) const LIBRARY: &str = "androidx.car.app:app";

/// `config` is app.json as it stands. Only an app with this key has the whole file checked here.
pub(super) fn declared(app: &Path, config: &serde_json::Value) -> Result<Option<CarAppService>> {
    if config["host"]["android"]["carAppService"].is_null() {
        return Ok(None);
    }
    let manifest = crate::hybrid_verify::app_manifest(app)?;
    Ok(manifest.car_app_service())
}

pub(super) fn check(car: &CarAppService, libraries: &mut Libraries) {
    if !libraries.has_car_library {
        libraries.refusals.push(format!(
            "host.android.carAppService names {} and no module of the app has the Car App Library. Add {LIBRARY}-projected to modules/<slug>/android/SDK, or the AARs of its lockfile to modules/<slug>/android, in the module that has this class. Import a call or a view of that module in the app.",
            car.name
        ));
    }
    if libraries.names(APPLICATION) {
        libraries.refusals.push(format!(
            "host.android.carAppService writes {APPLICATION}, and a library of the app declares it too. Mark the element in android/AndroidManifest.xml with tools:node=\"remove\", or remove carAppService from app.json."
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
pub(super) fn permission(category: &str) -> Option<String> {
    match category {
        "POI" => Some(MAP.into()),
        "NAVIGATION" => Some(NAVIGATION.into()),
        _ => None,
    }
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
            r#"<manifest><application><meta-data android:name="{APPLICATION}" android:resource="@xml/automotive_app_desc"/><meta-data android:name="{LEVEL}" android:value="{}"/></application></manifest>"#,
            car.min_api_level
        ),
    })
}

/// The component digest covers the builder's preview. Check the signed APK against the
/// current app.json too. Without an app directory the APK must still have all the parts or none.
pub(crate) fn verify(
    tree: &str,
    file: bool,
    library_resources: bool,
    manifest: Option<&contract::Manifest>,
    read: impl FnOnce() -> Result<(String, String)>,
) -> Result<()> {
    use crate::verify::{attribute, quoted};
    const SERVICE: &str = "          E: service ";
    const META: &str = "          E: meta-data ";
    const PERMISSION: &str = "      E: uses-permission ";
    const NAME: &str = "name(0x01010003)";
    const ERROR: &str = "The APK disagrees with host.android.carAppService. Rebuild the APK.";
    let expected = manifest.and_then(contract::Manifest::car_app_service);
    let mut service = None;
    let mut resource = None;
    let mut level = None;
    let mut permissions = Vec::new();
    let mut lines = tree.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let Some(element) = [SERVICE, META, PERMISSION]
            .into_iter()
            .find(|e| line.starts_with(e))
        else {
            continue;
        };
        let mut block = line.to_string();
        let indent = if element == PERMISSION {
            "       "
        } else {
            "           "
        };
        while let Some(row) = lines.next_if(|row| row.starts_with(indent)) {
            block.push_str(row);
        }
        let value = |tag, key| {
            let values = attribute(&block, tag, key)?;
            (values.len() == 1).then(|| values[0])
        };
        let name = value(element, NAME).and_then(quoted).unwrap_or_default();
        match element {
            SERVICE
                if value("                  E: action ", NAME).and_then(quoted) == Some(ACTION) =>
            {
                let category = value("                  E: category ", NAME)
                    .and_then(quoted)
                    .and_then(|s| s.strip_prefix("androidx.car.app.category."))
                    .filter(|s| matches!(*s, "POI" | "NAVIGATION" | "WEATHER" | "IOT" | "MEDIA"))
                    .ok_or(ERROR)?;
                if name.is_empty()
                    || service.is_some()
                    || block.lines().count() != 8
                    || !block.contains("              E: intent-filter ")
                    || value(SERVICE, "exported(0x01010010)") != Some("true")
                {
                    return Err(ERROR.into());
                }
                service = Some((name.to_owned(), category.to_owned()));
            }
            META if matches!(name, APPLICATION | LEVEL) && block.lines().count() != 3 => {
                return Err(ERROR.into())
            }
            META if name == APPLICATION && resource.is_none() => {
                resource = Some(value(META, "resource(0x01010025)").ok_or(ERROR)?.to_owned());
            }
            META if name == LEVEL && level.is_none() => {
                level = Some(
                    value(META, "value(0x01010024)")
                        .ok_or(ERROR)?
                        .parse::<u64>()
                        .map_err(|_| ERROR)?,
                );
            }
            META if matches!(name, APPLICATION | LEVEL) => return Err(ERROR.into()),
            PERMISSION if matches!(name, MAP | NAVIGATION) => {
                permissions.push(name.to_owned());
            }
            _ => {}
        }
    }
    // Without a service, the descriptor is one that a library of the app brings.
    if expected.is_none() && service.is_none() && level.is_none() && permissions.is_empty() {
        return match resource {
            Some(_) if library_resources => Ok(()),
            None if !file => Ok(()),
            _ => Err(ERROR.into()),
        };
    }
    let (name, category) = service.ok_or(ERROR)?;
    let level = level.ok_or(ERROR)?;
    let id = resource.ok_or(ERROR)?;
    if !file
        || manifest.is_some() && expected.is_none()
        || !(1..=8).contains(&level)
        || !permissions.into_iter().eq(permission(&category))
        || expected.is_some_and(|car| {
            car.name != name || car.category != category || car.min_api_level != level
        })
    {
        return Err(ERROR.into());
    }
    let (table, xml) = read()?;
    let descriptor = match xml.lines().collect::<Vec<_>>().as_slice() {
        [root, uses, name] => {
            root.starts_with("E: automotiveApp ")
                && uses.starts_with("    E: uses ")
                && name.strip_prefix("      A: name=").and_then(quoted) == Some("template")
        }
        _ => false,
    };
    if !descriptor || !crate::hybrid_verify::xml_file(&table, &id, FILE) {
        return Err(format!(
            "The carAppService descriptor must name only the template in {FILE}. Rebuild the APK."
        ));
    }
    Ok(())
}
