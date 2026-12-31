//! The redirects that a picture follows (LLP 1240.003 D1).

#[test]
fn macos_and_ios_follow_five_picture_redirects_to_https() {
    let ui_kit = include_str!("../../../../apple/image-pipeline/ImageDecodeScheduler.swift");
    let start = ui_kit.find("final class ImageSessionDelegate").unwrap();
    let end = ui_kit.find("final class NearbyImageInterests").unwrap();
    let source = super::image_sources()
        + "final class SessionView: NSView { var views: [UInt32: NSView] = [:] }\n"
        + &ui_kit[start..end]
        + include_str!("redirects.swift");
    super::run_swift(&source, Some(exact_scene_images::C_HEADER));
}
