// An Android build without this link carries no player that can report.
pub(crate) const AUDIO_REPORTS: bool = cfg!(any(
    exact_audio_reports,
    not(any(exact_core_product, target_os = "android"))
));
/// Whether an app's own Rust can draw a canvas here (LLP 1009). Such a canvas can fail.
pub const SURFACES: bool = cfg!(any(
    not(exact_core_product),
    exact_apple_world,
    exact_android_surfaces
));

pub(crate) const fn linked(images: bool) -> bool {
    images || AUDIO_REPORTS || SURFACES || cfg!(exact_file_error)
}

// The product that imports a folder can omit every other source of error events.
#[cfg(exact_file_error)]
const _: () = assert!(linked(false));
