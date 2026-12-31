//! Play Age Signals for Android (LLP 1172.008.000 §3.7).
use super::{language_model, local, push, push::Credentials, vision};
pub(super) use local::age_range::PACKAGE_ID as ID;

macro_rules! source {
    ($name:literal) => {
        include_str!(concat!(
            "../../../../modules/packages/age-range/android/",
            $name
        ))
    };
}

pub(super) const KOTLIN: &str = source!("PlayAge.kt");
pub(super) const MANIFEST: &str = source!("AndroidManifest.xml");
// These packages already link the same Play services tasks and basement libraries.
// Their Gradle project selects the versions of AndroidX for the whole app.
pub(super) fn project(
    plan: &exact_plan::Plan,
    credentials: Option<Credentials>,
) -> [(&'static str, &'static str); 5] {
    let shared = vision::faces(plan)
        || language_model::provider(plan).is_some()
        || push::used(plan)
        || matches!(credentials, Some(Credentials::Signal | Credentials::Google));
    let (properties, lock) = if shared {
        ("sharedPlayServices=true", source!("shared.lockfile"))
    } else {
        ("", source!("gradle.lockfile"))
    };
    [
        ("gradle.properties", properties),
        ("build.gradle", source!("build.gradle")),
        ("settings.gradle", source!("settings.gradle")),
        ("gradle.lockfile", lock),
        (
            "gradle/verification-metadata.xml",
            source!("gradle/verification-metadata.xml"),
        ),
    ]
}

pub(super) fn provider(plan: &exact_plan::Plan) -> Option<&str> {
    local::provider_ids(plan).find(|id| local::provider_interface(id) == ID)
}
