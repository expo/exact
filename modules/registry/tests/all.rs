// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "android_hooks.rs"]
mod android_hooks;
#[path = "betapkg_s1_android.rs"]
mod betapkg_s1_android;
#[path = "betapkg_s1_parity.rs"]
mod betapkg_s1_parity;
#[path = "betapkg_s1_qualification.rs"]
mod betapkg_s1_qualification;
#[path = "betapkg_s1_release.rs"]
mod betapkg_s1_release;
#[path = "betapkg_s2_android.rs"]
mod betapkg_s2_android;
#[path = "betapkg_s3_qualification.rs"]
mod betapkg_s3_qualification;
#[path = "export.rs"]
mod export;
#[path = "package_codegen.rs"]
mod package_codegen;
