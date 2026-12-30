use super::*;

#[test]
fn seeded_window_capture_keeps_only_the_newest_waiting_frame() {
    let (_, frame) = local::install::files("window-capture")
        .unwrap()
        .into_iter()
        .find(|(name, _)| name == "macos/Frame.swift")
        .unwrap();
    let fixture = include_str!("../../../tests/WindowCaptureTest.swift");
    let provider = provider_source("window-capture");
    run_provider(fixture, &format!("{frame}\n{provider}"));
}

fn run_window_audio_test(recording: bool) {
    let (shared, _) = include_str!("../../../tests/WindowCaptureTest.swift")
        .split_once("@main")
        .unwrap();
    let fixture = include_str!("../../../tests/WindowAudioTest.swift");
    let files = local::install::files("window-capture").unwrap();
    let source = |name| &files.iter().find(|(path, _)| path == name).unwrap().1;
    let frame = source("macos/Frame.swift");
    let audio = source("macos/Audio.swift.in")
        .replace("import ExactAppModules", "")
        .replace("import ExactModules", "");
    let guide = fs::read_to_string(root().join("modules/AUTHORING.md")).unwrap();
    let mut provider = provider_source("window-capture");
    let test = if recording {
        with_window_encoder(&mut provider, &guide);
        // Hold audio until the shutdown task has scheduled finish or called it directly.
        let stop = provider
            .find("try await encoder.stop(after: worker)")
            .unwrap();
        let drain = provider[..stop].rfind("do {").unwrap();
        provider.insert_str(drain, "defer { resume.signal() }\n    ");
        let (samples, _) = fixture.split_once("@main").unwrap();
        let recording = include_str!("../../../tests/WindowRecordingTest.swift");
        let encoder = source("macos/Encoder.swift.in").replace(
            "try Self.check(result)",
            "try Self.check(drainStatus(result))",
        );
        format!("{shared}\n{samples}\n{recording}\n{encoder}")
    } else {
        format!("{shared}\n{fixture}")
    };
    let provider = with_window_audio(provider, window_audio_guide(&guide));
    run_provider(&test, &format!("{frame}\n{audio}\n{provider}"));
}

#[test]
fn window_capture_keeps_app_audio_on_the_video_clock() {
    run_window_audio_test(false);
}

#[test]
fn window_capture_finishes_after_both_recording_callbacks() {
    run_window_audio_test(true);
}

fn window_encoder_source() -> String {
    let files = local::install::files("window-capture").unwrap();
    let source = |name| &files.iter().find(|(path, _)| path == name).unwrap().1;
    format!(
        "{}\n{}",
        source("macos/Frame.swift"),
        source("macos/Encoder.swift.in")
    )
}

#[test]
fn window_capture_decodes_from_a_requested_keyframe_while_encoding_continues() {
    run_provider(
        include_str!("../../../tests/WindowEncoderTest.swift"),
        &window_encoder_source(),
    );
}

#[test]
fn seeded_window_capture_survives_a_reset_without_an_output_callback() {
    let (source, _) = include_str!("../../../tests/WindowEncoderTest.swift")
        .split_once("@main")
        .unwrap();
    let encoder = window_encoder_source()
        .replace("VTCompressionSessionEncodeFrame(", "acceptFrame(")
        .replace("VTCompressionSessionCompleteFrames(", "failDrain(");
    let reset = r#"
func acceptFrame(
  _ session: VTCompressionSession, imageBuffer: CVImageBuffer,
  presentationTimeStamp: CMTime, duration: CMTime, frameProperties: CFDictionary?,
  infoFlagsOut: UnsafeMutablePointer<VTEncodeInfoFlags>?, outputHandler: VTCompressionOutputHandler
) -> OSStatus {
  noErr
}

func failDrain(_ session: VTCompressionSession, untilPresentationTimeStamp: CMTime) -> OSStatus {
  kVTInvalidSessionErr
}

@main struct Main {
  static func main() async throws {
    let encoder = try WindowEncoder { _ in fatalError("unexpected sample") }
    weak var pool: CVPixelBufferPool?
    pool = encoder.pool
    Source(device: MTLCreateSystemDefaultDevice()!).send(0, to: encoder)
    precondition(pool != nil && encoder.dropped == 0)
    do {
      try await encoder.stop()
      fatalError("lost the drain error")
    } catch let failure as WindowEncoder.Failure {
      precondition(failure.status == kVTInvalidSessionErr && pool == nil)
    }
  }
}"#;
    run_provider(&format!("{source}{reset}"), &encoder);
}

#[test]
fn window_capture_refuses_an_encoder_without_hardware_acceleration() {
    // Simulate a software encoder by querying a property the session sets to false.
    let encoder = window_encoder_source().replace(
        "kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder",
        "kVTCompressionPropertyKey_AllowFrameReordering",
    );
    run_provider(
        r#"@main struct Main {
  static func main() throws {
    do {
      _ = try WindowEncoder { _ in }
      fatalError("accepted software encoding")
    } catch let failure as WindowEncoder.Failure {
      precondition(failure.status == kVTCouldNotFindVideoEncoderErr)
    }
  }
}"#,
        &encoder,
    );
}
