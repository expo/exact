use std::path::PathBuf;

pub(super) fn sources(sdk: &str, runtime: &mut Vec<PathBuf>) {
    let path = crate::root().join("apple/frame-health");
    if matches!(sdk, "macosx" | "iphoneos" | "iphonesimulator") {
        runtime.extend([
            path.join("FrameRollup.swift"),
            path.join("PassiveFrames.swift"),
        ]);
    }
    if matches!(sdk, "iphoneos" | "iphonesimulator") {
        runtime.push(path.join("UpdateLink.swift"));
    }
}

pub(super) fn mac_host(sdk: &str, providers: bool, registry: &mut String) {
    if sdk == "macosx" && providers {
        registry.push_str(include_str!(
            "../../../../frame-health/MacFrameHealth.swift"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_health_inputs_follow_native_sdk_and_provider_selection() {
        for (sdk, swift_files) in [
            ("macosx", 2),
            ("iphoneos", 3),
            ("iphonesimulator", 3),
            ("watchos", 0),
            ("watchsimulator", 0),
            ("xros", 0),
            ("xrsimulator", 0),
            ("", 0),
        ] {
            let mut runtime = Vec::new();
            sources(sdk, &mut runtime);
            assert_eq!(runtime.len(), swift_files, "{sdk}");
            assert!(runtime.iter().all(|path| path.is_file()), "{sdk}");
            for providers in [false, true] {
                let mut swift = String::new();
                mac_host(sdk, providers, &mut swift);
                assert_eq!(!swift.is_empty(), sdk == "macosx" && providers, "{sdk}");
            }
        }
    }
}
