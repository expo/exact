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
    providers(images, AUDIO_REPORTS || SURFACES, cfg!(exact_file_error))
}

const fn providers(images: bool, media: bool, picker: bool) -> bool {
    images || media || picker
}

#[test]
fn android_picker_error_without_media() {
    assert!(!providers(false, false, false));
    assert!(providers(false, false, true));
    assert!(linked(true));
    if !AUDIO_REPORTS && !SURFACES {
        assert_eq!(linked(false), cfg!(exact_file_error));
    }
}
