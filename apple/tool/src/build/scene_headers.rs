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
mod tests {
    use super::*;

    #[test]
    fn session_bridge_compiles_for_vectors_with_and_without_image_records() {
        let dir = tempfile::tempdir().unwrap();
        for images in [false, true] {
            let (h, _) = scene_headers(false, true, true, true, images, false);
            std::fs::write(dir.path().join("Scene.h"), h).unwrap();
            let source = dir.path().join("bridge.c");
            std::fs::write(
                &source,
                "#include \"Session.h\"\n#ifdef IMAGES\nvoid check(void) { (void)&exact_images_sizes; }\n#endif\n",
            )
            .unwrap();
            let mut cc = std::process::Command::new("cc");
            cc.args(["-fsyntax-only", "-DVECTORS", "-I../include", "-I"])
                .arg(dir.path());
            if images {
                cc.arg("-DIMAGES");
            }
            let out = cc.arg(&source).output().unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    fn catalogues() -> impl Iterator<Item = [bool; 6]> {
        (0..64).map(|flags| [1, 2, 4, 8, 16, 32].map(|bit| flags & bit != 0))
    }

    #[test]
    fn vector_headers_use_the_publishers_kind_ids_with_and_without_images() {
        for flags in catalogues() {
            let [admission, vectors, native, typography, images, tier2] = flags;
            if !vectors {
                continue;
            }
            let (_, swift) = scene_headers(admission, vectors, native, typography, images, tier2);
            macro_rules! kind {
                ($name:ident) => {
                    if images {
                        exact_scene_images::Kind::$name as u32
                    } else {
                        exact_scene::Kind::$name as u32
                    }
                };
            }
            for (name, value) in [
                ("svg", kind!(Svg)),
                ("progress", kind!(Progress)),
                ("nativeview", kind!(NativeView)),
            ] {
                let expected = format!("case `{name}` = {value}");
                assert!(
                    swift.lines().any(|line| line == expected),
                    "missing {expected} for {flags:?}"
                );
            }
        }
    }

    #[test]
    fn headers_match_the_active_tables_for_all_64_catalogues() {
        for flags in catalogues() {
            let [admission, vectors, native, typography, images, tier2] = flags;
            let (h, swift) = scene_headers(admission, vectors, native, typography, images, tier2);
            assert_eq!(h.contains("ExactSceneGlyphLines"), tier2, "{flags:?}");
            assert_eq!(
                swift.contains(".glyphlines") || swift.contains("case `glyphlines`"),
                tier2,
                "{flags:?}"
            );
            assert_eq!(h.contains("ExactSceneImageSource"), images, "{flags:?}");
            assert_eq!(h.contains("ExactSceneVector"), vectors, "{flags:?}");
        }
    }
}
