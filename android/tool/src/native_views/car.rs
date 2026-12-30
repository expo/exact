//! Android Auto services share one discovery descriptor.

use super::{catalog, libraries::Libraries, write, Result};
use contract::CarAppService;
use exact_module_schema::{android::Component, BundleContribution};
use std::path::Path;

const APPLICATION: &str = "com.google.android.gms.car.application";
const LEVEL: &str = "androidx.car.app.minCarApiLevel";
const MAP: &str = "androidx.car.app.MAP_TEMPLATES";
const NAVIGATION: &str = "androidx.car.app.NAVIGATION_TEMPLATES";
const CATEGORIES: [&str; 5] = ["POI", "NAVIGATION", "WEATHER", "IOT", "MEDIA"];
const ACTION: &str = "androidx.car.app.CarAppService";
pub(crate) const MESSAGING: &str = "dev.exact.car.CarMessagingService";
pub(super) const MESSAGE_ACTION: &str = "androidx.car.app.messaging.action.HANDLE_CAR_MESSAGING";
/// The host's class that the app's service extends.
pub(super) const BASE: &str = "dev.exact.car.PoiCarAppService";
const SOURCE: &str = include_str!("PoiCarAppService.kt");
pub(crate) const FILE: &str = "res/xml/automotive_app_desc.xml";
pub(super) const LIBRARY: &str = "androidx.car.app:app";

fn messaging(manifest: &contract::Manifest) -> bool {
    manifest.json["host"]["android"]["carMessagingService"] == true
}

pub(super) fn declared(
    app: &Path,
    config: &serde_json::Value,
) -> Result<(Option<CarAppService>, bool)> {
    let android = &config["host"]["android"];
    if android["carAppService"].is_null()
        && android["carMessagingService"].is_null()
        && !app.join(".shells/app.json").is_file()
    {
        return Ok((None, false));
    }
    let manifest = crate::hybrid_verify::app_manifest(app)?;
    Ok((manifest.car_app_service(), messaging(&manifest)))
}

pub(super) fn check(car: &CarAppService, libraries: &mut Libraries) {
    if !libraries.has_car_library {
        libraries.refusals.push(format!(
            "host.android.carAppService names {} and no module of the app has the Car App Library. Add {LIBRARY}-projected to modules/<slug>/android/SDK, or the AARs of its lockfile to modules/<slug>/android, in the module that has this class. Import a call or a view of that module in the app.",
            car.name
        ));
    }
}

pub(super) fn check_descriptor(libraries: &mut Libraries) {
    if libraries.names(APPLICATION) {
        libraries.refusals.push(format!(
            "Exact generates {APPLICATION} for carAppService, carMessagingService or mediaBrowserService, and a library of the app declares it too. Mark the library element in android/AndroidManifest.xml with tools:node=\"remove\"."
        ));
    }
}

fn filter(category: &str) -> String {
    format!(
        r#"<intent-filter><action android:name="{ACTION}"/><category android:name="androidx.car.app.category.{}"/></intent-filter>"#,
        category
    )
}

pub(super) fn is_car(component: &Component) -> bool {
    matches!(component.filters.as_slice(), [value] if CATEGORIES.iter().any(|category| *value == filter(category)))
}

/// Write the base class and declare the service.
pub(super) fn stage(car: &CarAppService, dir: &Path, libraries: &mut Libraries) -> Result<()> {
    check(car, libraries);
    write(dir, "PoiCarAppService.kt", SOURCE)?;
    libraries.declare(Component {
        element: "service".into(),
        name: car.name.clone(),
        attributes: [("exported".into(), "true".into())].into(),
        metadata: Default::default(),
        properties: Default::default(),
        filters: vec![filter(&car.category)],
    });
    Ok(())
}

pub(super) fn stage_messaging(dir: &Path, libraries: &mut Libraries) -> Result<()> {
    write(
        dir,
        "CarMessagingService.kt",
        include_str!("CarMessagingService.kt"),
    )?;
    libraries.declare(messaging_service());
    Ok(())
}

pub(super) fn messaging_service() -> Component {
    Component {
        element: "service".into(),
        name: MESSAGING.into(),
        attributes: [("exported".into(), "true".into())].into(),
        metadata: Default::default(),
        properties: Default::default(),
        filters: vec![format!(
            r#"<intent-filter><action android:name="{MESSAGE_ACTION}"/></intent-filter>"#
        )],
    }
}

/// The permission of the car host for the templates that draw a map.
pub(super) fn permission(category: &str) -> Option<String> {
    match category {
        "POI" => Some(MAP.into()),
        "NAVIGATION" => Some(NAVIGATION.into()),
        _ => None,
    }
}

fn capabilities(screens: bool, media: bool, messages: bool) -> impl Iterator<Item = &'static str> {
    [
        screens.then_some("template"),
        media.then_some("media"),
        messages.then_some("notification"),
    ]
    .into_iter()
    .flatten()
}

pub(super) fn metadata(
    car: Option<&CarAppService>,
    media: bool,
    messages: bool,
    resources: &Path,
) -> Result<BundleContribution> {
    let folder = resources.join("xml");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let uses: String = capabilities(car.is_some(), media, messages)
        .map(|name| format!(r#"<uses name="{name}"/>"#))
        .collect();
    write(
        &folder,
        "automotive_app_desc.xml",
        format!("<automotiveApp>{uses}</automotiveApp>"),
    )?;
    let level = car
        .map(|car| {
            format!(
                r#"<meta-data android:name="{LEVEL}" android:value="{}"/>"#,
                car.min_api_level
            )
        })
        .unwrap_or_default();
    Ok(BundleContribution::AndroidManifestFragment {
        path: "app.json".into(),
        xml: format!(
            r#"<manifest><application><meta-data android:name="{APPLICATION}" android:resource="@xml/automotive_app_desc"/>{level}</application></manifest>"#
        ),
    })
}

/// The component digest covers the builder's preview. Check the signed APK against the
/// current app.json too. Without an app directory the APK must still have all the parts or none.
/// For messaging, return the tree without the two verified host declarations. An app
/// with no linked module has no library digest to cover them.
pub(crate) fn verify(
    tree: &str,
    file: bool,
    library_resources: bool,
    manifest: Option<&contract::Manifest>,
    read: impl FnOnce() -> Result<(String, String)>,
) -> Result<Option<String>> {
    use crate::verify::{attribute, quoted};
    const SERVICE: &str = "          E: service ";
    const META: &str = "          E: meta-data ";
    const PERMISSION: &str = "      E: uses-permission ";
    const NAME: &str = "name(0x01010003)";
    const ERROR: &str = "Check host.android.carAppService, host.android.carMessagingService and host.android.mediaBrowserService against the APK. Rebuild the APK.";
    let expected = manifest.and_then(contract::Manifest::car_app_service);
    let browser = manifest.and_then(catalog::name);
    let event = format!(":{NAME}=\"{}\"", catalog::ACTION);
    let message_event = format!(":{NAME}=\"{MESSAGE_ACTION}\"");
    let mut messages = None;
    let mut media = None;
    let mut service = None;
    let mut resource = None;
    let mut descriptor = String::new();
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
                if name == MESSAGING
                    || block.contains(&message_event)
                    || block.contains(&event) =>
            {
                let marker = name == MESSAGING;
                let action = if marker {
                    MESSAGE_ACTION
                } else {
                    catalog::ACTION
                };
                if name.is_empty()
                    || (marker && messages.is_some())
                    || (!marker && media.is_some())
                    || block.lines().count() != 6
                    || !block.contains("              E: intent-filter ")
                    || value(SERVICE, "exported(0x01010010)") != Some("true")
                    || value("                  E: action ", NAME).and_then(quoted) != Some(action)
                {
                    return Err(ERROR.into());
                }
                if marker {
                    messages = Some(block);
                } else {
                    media = Some(name.to_owned());
                }
            }
            SERVICE
                if value("                  E: action ", NAME).and_then(quoted) == Some(ACTION) =>
            {
                let category = value("                  E: category ", NAME)
                    .and_then(quoted)
                    .and_then(|s| s.strip_prefix("androidx.car.app.category."))
                    .filter(|s| CATEGORIES.contains(s))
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
                descriptor = block;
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
    if manifest.is_some() && browser != media.as_deref() {
        return Err(
            "The APK disagrees with host.android.mediaBrowserService. Rebuild the APK.".into(),
        );
    }
    if manifest.is_some_and(|m| {
        messaging(m) != messages.is_some() || expected.is_some() != service.is_some()
    }) {
        return Err(ERROR.into());
    }
    if let Some((name, category)) = &service {
        let level = level.ok_or(ERROR)?;
        if !(1..=8).contains(&level)
            || !permissions.into_iter().eq(permission(category))
            || expected.is_some_and(|car| {
                car.name != *name || car.category != *category || car.min_api_level != level
            })
        {
            return Err(ERROR.into());
        }
    } else if level.is_some() || !permissions.is_empty() {
        return Err(ERROR.into());
    }
    if service.is_none() && media.is_none() && messages.is_none() {
        return match resource {
            Some(_) if library_resources => Ok(None),
            None if !file => Ok(None),
            _ => Err(ERROR.into()),
        };
    }
    let id = resource.ok_or(ERROR)?;
    if !file {
        return Err(ERROR.into());
    }
    let (table, xml) = read()?;
    let mut lines = xml.lines();
    let root = lines
        .next()
        .is_some_and(|line| line.starts_with("E: automotiveApp "));
    let uses = capabilities(service.is_some(), media.is_some(), messages.is_some()).all(|name| {
        lines
            .next()
            .is_some_and(|line| line.starts_with("    E: uses "))
            && lines
                .next()
                .and_then(|line| line.strip_prefix("      A: name="))
                .and_then(quoted)
                == Some(name)
    });
    if !root
        || !uses
        || lines.next().is_some()
        || !crate::hybrid_verify::xml_file(&table, &id, FILE)
    {
        return Err(format!("The capabilities in {FILE} must match carAppService, carMessagingService and mediaBrowserService. Rebuild the APK."));
    }
    Ok(messages.map(|service| tree.replacen(&service, "", 1).replacen(&descriptor, "", 1)))
}
