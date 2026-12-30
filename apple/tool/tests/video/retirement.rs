//! Native playback from a playlist, a saved file and a bundled file.
use super::check_simulator_sources;

#[path = "playlist.rs"]
mod playlist;

#[test]
fn outgoing_video_pauses_without_losing_its_frame() {
    // The probe's session view stands in for the scene that `syncVideoFace` reads.
    let (view, _) = include_str!("../../../video/VideoView.swift")
        .split_once("  func clipVideoCorners(")
        .unwrap();
    let files = include_str!("../../../image-pipeline/ExactAppFiles.swift");
    let clip = include_bytes!("../../../../host/macos/tests/mail/clip.mp4");
    let probe =
        include_str!("../VideoRetirement.swift").replace("CLIP_BYTES", &format!("{clip:?}"));
    let policy = exact_apple_tool::admit::Playback::default().swift();
    playlist::check(|base| {
        let probe = probe.replace("PLAYLIST_BASE", base);
        let check = include_str!("Playlist.swift").replace("PLAYLIST_BASE", base);
        check_simulator_sources(
            &[
                &check,
                include_str!("../../../video/PlaybackControls.swift"),
                include_str!("../../../video/VideoResolution.swift"),
                include_str!("../../../video/VideoStart.swift"),
                include_str!("../../../video/VideoPart.swift"),
                &format!("{policy}{view}}}\n{files}\n{probe}"),
                include_str!("../../../swift/FieldCommands.swift"),
                include_str!("../../../video/VideoSeek.swift"),
            ],
            "video retirement passed",
        );
    });
}
