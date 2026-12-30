//! The offline detector and the folders its installed app may read.
use super::{kotlin_literals, local, Result};
use std::path::Path;

pub(super) use local::vision::PACKAGE_ID as ID;
pub(super) const PACKAGE: &str = "exact.modules.exact_vision";

macro_rules! source {
    ($name:literal) => {
        include_str!(concat!(
            "../../../../modules/packages/vision/android/",
            $name
        ))
    };
}
pub(super) const MANIFEST: &str = source!("AndroidManifest.xml");
pub(super) const PROJECT: [(&str, &str); 4] = [
    ("build.gradle", source!("build.gradle")),
    ("settings.gradle", source!("settings.gradle")),
    ("gradle.lockfile", source!("gradle.lockfile")),
    (
        "gradle/verification-metadata.xml",
        source!("gradle/verification-metadata.xml"),
    ),
];
pub(super) const NATIVE: (&str, &str) = (
    "com.google.mlkit:face-detection:16.1.7",
    "jni/arm64-v8a/libface_detector_v2_jni.so",
);

pub(super) fn provider(plan: &exact_plan::Plan) -> Option<&str> {
    local::provider_ids(plan).find(|id| local::provider_interface(id) == ID)
}

pub(super) fn sources(app: &Path) -> Result<[(&'static str, String); 2]> {
    let folders = kotlin_literals(&local::vision::folders(app)?)?;
    let files = include_str!("../../../hybrid/app/src/main/java/exact/android/images/AppFiles.kt")
        .replacen(
            "package exact.android.images",
            &format!("package {PACKAGE}"),
            1,
        );
    let faces = format!(
        "{}\nprivate val readable = listOf<String>({folders})\n",
        source!("Faces.kt")
    );
    Ok([("VisionFiles.kt", files), ("Faces.kt", faces)])
}
