//! The on-device prompt client and its locked ML Kit libraries (LLP 1133.016).
use super::{age, libraries::Libraries, maps, push, push::Credentials, vision, Result};
use exact_module_schema::{
    local::{self, language_model},
    ModuleSchema, Target,
};
use exact_pkg_notifications as notifications;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) const ID: &str = language_model::PACKAGE_ID;
pub(super) const PACKAGE: &str = "exact.modules.exact_language_model";
pub(super) const BIND: &str = "com.google.android.apps.aicore.service.BIND_SERVICE";

macro_rules! files {
    ($dir:literal: $($name:expr),*) => {
        [$(($name, include_str!(concat!(
            "../../../../modules/packages/language-model/android/", $dir, $name
        )))),*]
    };
}

const VERIFICATION: &str = "gradle/verification-metadata.xml";
const REVIEWED: &str = files!["prompt/": "gradle/verification-metadata.xml"][0].1;

pub(super) struct SharedLock {
    lock: String,
    verification: String,
}

// The SDK owns the combined classpath. Resolve the package separately against just
// its part of that lock, so local archives never inherit the package's approvals.
pub(super) fn shared_lock(app: &Path, plan: &exact_plan::Plan) -> Result<Option<SharedLock>> {
    let mut selected = None;
    let root = app.canonicalize().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let root = dunce::simplified(&root);
    for id in local::provider_ids(plan).filter(|id| local::app_owned(id)) {
        let sdk = root
            .join("modules")
            .join(local::slug(id)?)
            .join("android/SDK");
        if !sdk
            .join("gradle.lockfile")
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            continue;
        }
        let inputs = local::inputs(app, id)?;
        let read = |name: &str| {
            let path = sdk.join(name);
            if !inputs.contains(&path) {
                bail!("{id}: supply android/SDK/{name} to lock exactLanguageModel.");
            }
            std::fs::read_to_string(path).map_err(|e| format!("{id}: {name}: {e}"))
        };
        let mut pins = BTreeSet::new();
        let lock = read("gradle.lockfile")?;
        for (pin, configurations) in lock.lines().filter_map(|line| line.split_once('=')) {
            let mut names = configurations.split(',');
            if !names.clone().any(|name| name == "exactLanguageModel") {
                continue;
            }
            if !names.any(|name| matches!(name, "runtimeClasspath" | "releaseRuntimeClasspath"))
                || pin == "empty"
            {
                bail!("{id}: {pin} must be locked for both exactLanguageModel and the SDK runtime. Run `gradle --write-locks --write-verification-metadata sha256 dependencies` in android/SDK.");
            }
            pins.insert(pin);
        }
        if pins.is_empty() {
            continue;
        }
        if let Some((other, _)) = selected {
            bail!("{other} and {id} both lock exactLanguageModel. Resolve the model in one selected Android SDK.");
        }
        let xml = read(VERIFICATION)?;
        let verification = verification(&xml).map_err(|e| format!("{id}: {VERIFICATION}: {e}"))?;
        let mut lock = String::new();
        for pin in pins {
            lock.push_str(&format!("{pin}=runtimeClasspath\n"));
        }
        lock.push_str("empty=\n");
        selected = Some((id, SharedLock { lock, verification }));
    }
    Ok(selected.map(|(_, lock)| lock))
}

// Keep every checksum the package knows and take the others from the SDK. Gradle also
// verifies parent POMs, which no lock lists. The lock alone selects the versions.
fn verification(xml: &str) -> Result<String> {
    let reviewed = roxmltree::Document::parse(REVIEWED).map_err(|e| e.to_string())?;
    let sdk = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = sdk.root_element();
    let config = root.children().find(|n| n.has_tag_name("configuration"));
    if !root.has_tag_name("verification-metadata")
        || !config.is_some_and(|c| {
            c.children()
                .any(|n| n.has_tag_name("verify-metadata") && n.text() == Some("true"))
                && !c.descendants().any(|n| n.has_tag_name("trust"))
        })
    {
        bail!("Set verify-metadata to true and remove trusted-artifacts exemptions in the SDK.");
    }
    let mut known = artifacts(&reviewed)
        .map(artifact_key)
        .collect::<Result<BTreeSet<_>>>()?;
    let mut extra = String::new();
    for artifact in artifacts(&sdk) {
        if known.insert(artifact_key(artifact)?) {
            let component = artifact.parent().ok_or("Expected a component")?;
            let start = component.range().start;
            let children = component.first_child().ok_or("Expected an artifact")?;
            extra.push_str(&xml[start..children.range().start]);
            extra.push_str(&xml[artifact.range()]);
            extra.push_str("</component>");
        }
    }
    Ok(REVIEWED.replace("</components>", &(extra + "</components>")))
}

fn artifacts<'a, 'input>(
    doc: &'a roxmltree::Document<'input>,
) -> impl Iterator<Item = roxmltree::Node<'a, 'input>> {
    doc.descendants()
        .filter(|node| node.has_tag_name("artifact"))
}

fn artifact_key<'a>(artifact: roxmltree::Node<'a, '_>) -> Result<[&'a str; 4]> {
    let component = artifact.parent().ok_or("Expected a component")?;
    let [group, name, version] =
        ["group", "name", "version"].map(|a| component.attribute(a).unwrap_or_default());
    let key = [
        group,
        name,
        version,
        artifact.attribute("name").unwrap_or_default(),
    ];
    if !component.has_tag_name("component")
        || !component.parent().is_some_and(|p| {
            p.has_tag_name("components") && p.parent() == Some(artifact.document().root_element())
        })
        || key.iter().any(|s| s.trim().is_empty())
    {
        bail!("Put each named artifact under components/component with a group, name and version. Regenerate the SDK verification file with Gradle.");
    }
    Ok(key)
}

// Gradle resolves a single copy of Guava, AndroidX and the transport runtime for the app.
pub(super) fn project<'a>(
    plan: &exact_plan::Plan,
    credentials: Option<Credentials>,
    shared: Option<&'a SharedLock>,
) -> Option<[(&'static str, &'a str); 5]> {
    let faces = vision::faces(plan);
    macro_rules! variant {
        ($folder:literal, $prefix:literal, $partner:literal $(, $lock:literal)?) => {{
            let [immediate, signal, plain @ ..] = files![$folder:
                concat!($partner, "-immediate.lockfile"), concat!($partner, "-signal.lockfile")
                $(, $lock)?];
            match credentials {
                None => (concat!($prefix, "partner=", $partner), plain.first()?.1),
                Some(Credentials::Immediate) => (concat!($prefix, "partner=", $partner, "\npasskeys=immediate"), immediate.1),
                Some(Credentials::Signal | Credentials::Google) => (concat!($prefix, "partner=", $partner, "\npasskeys=signal"), signal.1),
            }
        }};
    }
    macro_rules! partners {
        ($($args:literal),+) => {
            if faces {
                variant!("prompt/faces/", "faces=true\n", $($args),+)
            } else {
                variant!("prompt/", "", $($args),+)
            }
        };
    }
    let (options, lock) = match (provider(plan).is_some(), maps::used(plan), push::used(plan)) {
        (true, false, false) => partners!("model", "gradle.lockfile"),
        (true, true, false) => partners!("maps", "maps.lockfile"),
        (true, false, true) => partners!("push", "push.lockfile"),
        (true, true, true) => partners!("both", "both.lockfile"),
        (false, true, true) => partners!("map-push", "map-push.lockfile"),
        (false, maps, false) if !faces && age::provider(plan).is_some() => {
            match (maps, credentials) {
                (true, None) => (
                    "partner=map-age",
                    files!["prompt/": "map-age.lockfile"][0].1,
                ),
                (true, Some(Credentials::Immediate)) => (
                    "partner=map-age\npasskeys=immediate",
                    files!["prompt/": "map-age-immediate.lockfile"][0].1,
                ),
                (false, Some(Credentials::Immediate)) => (
                    "partner=age\npasskeys=immediate",
                    files!["prompt/": "age-immediate.lockfile"][0].1,
                ),
                (true, _) => variant!("prompt/", "", "map-credentials"),
                (false, _) => return None,
            }
        }
        (false, true, false) if faces => variant!(
            "prompt/faces/",
            "faces=true\n",
            "map-credentials",
            "map-credentials.lockfile"
        ),
        (false, true, false) => variant!("prompt/", "", "map-credentials"),
        (false, false, true) if faces => variant!(
            "prompt/faces/",
            "faces=true\n",
            "face-push",
            "face-push.lockfile"
        ),
        (false, false, false) if faces => variant!("prompt/faces/", "faces=true\n", "face"),
        (false, false, _) => return None,
    };
    let [build, settings] = files!["prompt/": "build.gradle", "settings.gradle"];
    let (lock, verification) = match shared {
        Some(sdk) => (sdk.lock.as_str(), sdk.verification.as_str()),
        None if faces => (
            lock,
            files!["prompt/faces/": "verification-metadata.xml"][0].1,
        ),
        None => (lock, REVIEWED),
    };
    Some([
        build,
        settings,
        (VERIFICATION, verification),
        ("gradle.properties", options),
        ("gradle.lockfile", lock),
    ])
}
pub(super) const MANIFEST: &str = files!["prompt/": "AndroidManifest.xml"][0].1;
const SOURCES: [(&str, &str); 4] =
    files!["": "Model.kt", "Download.kt", "Availability.kt", "Prompt.kt"];

pub(super) fn provider(plan: &exact_plan::Plan) -> Option<&str> {
    local::provider_ids(plan).find(|id| local::provider_interface(id) == ID)
}

pub(super) fn sources(schema: &ModuleSchema) -> Result<BTreeMap<&str, &'static str>> {
    let mut files = BTreeMap::new();
    for slice in &schema.slices {
        for path in slice
            .adapter_sources(Target::Android)
            .ok_or("Missing ML Kit adapter")?
        {
            let name = path
                .strip_prefix("android/")
                .ok_or("Expected a Kotlin source")?;
            let (_, text) = SOURCES
                .iter()
                .find(|(n, _)| *n == name)
                .ok_or_else(|| format!("Unknown ML Kit source {path}"))?;
            files.insert(name, *text);
        }
    }
    Ok(files)
}

pub(super) fn record(
    plan: &exact_plan::Plan,
    id: &str,
    project: &[(&str, &str)],
) -> Result<(ModuleSchema, BTreeMap<String, String>)> {
    let schema = language_model::linked(plan, id)?;
    let mut hash = Sha256::new();
    for text in project
        .iter()
        .map(|&(_, text)| text)
        .chain([MANIFEST])
        .chain(sources(&schema)?.into_values())
    {
        hash.update(Sha256::digest(text));
    }
    Ok((
        schema,
        [(ID.into(), format!("{:x}", hash.finalize()))].into(),
    ))
}

/// Returns whether the selected packages linked together. A map alone uses its own project.
pub(super) fn link_shared(
    libraries: &mut Libraries,
    app: &Path,
    plan: &exact_plan::Plan,
    credentials: Option<Credentials>,
    dir: &Path,
    min_sdk: u32,
) -> Result<bool> {
    let model = provider(plan).is_some();
    let shared = if model { shared_lock(app, plan)? } else { None };
    let Some(files) = project(plan, credentials, shared.as_ref()) else {
        return Ok(false);
    };
    let mut packages = Vec::new();
    if age::provider(plan).is_some() {
        // Play services contributes its version metadata from this classpath.
        packages.push((age::MANIFEST, None));
    }
    if push::used(plan) {
        packages.push((
            notifications::ANDROID_PUSH_MANIFEST,
            // A shared SDK supplies its own approval for the DataStore version it locks.
            shared
                .is_none()
                .then_some(notifications::ANDROID_PUSH_NATIVE),
        ));
    }
    if maps::used(plan) {
        packages.push((maps::REVIEWED[0].1, Some(maps::NATIVE)));
    }
    if let Some(credentials) = credentials {
        packages.push((credentials.manifest(), None));
    }
    let faces = vision::faces(plan);
    if faces {
        packages.push((vision::MANIFEST, Some(vision::NATIVE)));
    }
    let id = if model {
        packages.push((MANIFEST, None));
        ID
    } else if faces {
        vision::ID
    } else if !maps::used(plan) {
        age::ID
    } else {
        maps::ID
    };
    libraries
        .link_packages(id, &files, &packages, dir, min_sdk)
        .map_err(|e| format!("{id} links the selected Android libraries with Gradle. {e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests;
