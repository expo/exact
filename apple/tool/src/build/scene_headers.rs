//! Exhaustive selection of generated `Scene.h` / `Scene.swift` header pairs across
//! feature catalogues (`LLP 1236.000` D3).

impl super::core_product::Selected {
    pub(super) fn scene_headers(
        &self,
        admission: bool,
        vectors: bool,
        native: bool,
        typography: bool,
        images: bool,
    ) -> (&'static str, &'static str) {
        let tier2 = self.is_tier2();
        if self.audio {
            exact_scene::audio_headers((admission, vectors, images, tier2))
        } else {
            scene_headers(admission, vectors, native, typography, images, tier2)
        }
    }
}

/// Select the generated C and Swift scene header pair for the build's active catalogue.
pub fn scene_headers(
    scene_admission: bool,
    vectors: bool,
    native_hints: bool,
    typography: bool,
    images: bool,
    tier2_text: bool,
) -> (&'static str, &'static str) {
    use exact_scene as scene;
    use exact_scene_images as img;
    let index = match (scene_admission, native_hints, typography) {
        (true, _, _) => 3,
        (_, true, _) => 2,
        (_, _, true) => 1,
        _ => 0,
    };
    let headers = match (tier2_text, vectors, images) {
        (true, true, true) => img::TIER2_VECTORS_HEADERS,
        (true, true, false) => scene::TIER2_VECTORS_HEADERS,
        (true, false, true) => img::TIER2_IMAGES_HEADERS,
        (true, false, false) => scene::TIER2_HEADERS,
        (false, true, false) => scene::VECTORS_HEADERS,
        (false, true, true) => [
            (img::VECTORS_C_HEADER, img::VECTORS_SWIFT),
            (
                img::VECTORS_TYPOGRAPHY_C_HEADER,
                img::VECTORS_TYPOGRAPHY_SWIFT,
            ),
            (img::VECTORS_NATIVE_C_HEADER, img::VECTORS_NATIVE_SWIFT),
            img::VECTORS_ADMISSION_HEADERS,
        ],
        (false, false, true) => [
            (img::C_HEADER, img::SWIFT),
            (img::TYPOGRAPHY_C_HEADER, img::TYPOGRAPHY_SWIFT),
            (scene::NATIVE_IMAGES_C_HEADER, scene::NATIVE_IMAGES_SWIFT),
            scene::ADMISSION_HEADERS[1],
        ],
        (false, false, false) => [
            (scene::C_HEADER, scene::SWIFT),
            (scene::TYPOGRAPHY_C_HEADER, scene::TYPOGRAPHY_SWIFT),
            (scene::NATIVE_C_HEADER, scene::NATIVE_SWIFT),
            scene::ADMISSION_HEADERS[0],
        ],
    };
    headers[index]
}

#[cfg(test)]
#[path = "scene_headers_tests.rs"]
mod tests;
