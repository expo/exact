@preconcurrency import AVFoundation
@_spi(Recorder) import ExactAppModules
import ExactModules
import UIKit

final class ExactMediaModule: RecordingProvider {
  private var movie: MovieCapture?
  private var finishing = false
  private var opening: Task<Void, Error>?

  override var busy: Bool { movie != nil || super.busy }

  func startVideoRecording(
    context call: CallContext, args: ExactMedia_StartVideoRecordingArgs
  ) async throws {
    guard !busy else {
      throw ModuleCallError.busy(resource: "microphone")
    }
    sessionId = call.sessionId
    let take = MovieCapture()
    movie = take
    let start = Task { [context, session] in
      guard try await context.request(.camera, for: call) else {
        throw ModuleCallError.grantDenied(capability: "media.camera")
      }
      guard try await context.request(.microphone, for: call) else {
        throw ModuleCallError.grantDenied(capability: "media.microphone")
      }
      try context.register(session, for: call)
      try await take.start(orientation: UIDevice.current.orientation)
      try Task.checkCancellation()
    }
    opening = start
    defer { opening = nil }
    do {
      try await withTaskCancellationHandler {
        try await start.value
      } onCancel: {
        start.cancel()
      }
      try Task.checkCancellation()
    } catch {
      take.cancel()
      movie = nil
      throw error
    }
  }

  private func current() throws -> MovieCapture {
    guard let movie, opening == nil, !finishing else {
      throw ModuleCallError.custom(code: "NotRecording", message: "Start a video recording first.")
    }
    return movie
  }

  func setVideoRecordingMuted(
    context: CallContext, args: ExactMedia_SetVideoRecordingMutedArgs
  ) async throws {
    if args.muted { opening?.cancel() }
    try await current().mute(args.muted)
  }

  func stopVideoRecording(
    context: CallContext, args: ExactMedia_StopVideoRecordingArgs
  ) async throws -> RecordingOutput {
    opening?.cancel()
    let take = try current()
    finishing = true
    defer {
      finishing = false
      movie = nil
    }
    return try await take.finish(session)
  }

  override func destroy() {
    opening?.cancel()
    movie?.cancel()
    movie = nil
    super.destroy()
  }
}

// Each take has its own delegate and queue. A late callback cannot enter a later take.
private final class MovieCapture: NSObject, @unchecked Sendable,
  AVCaptureAudioDataOutputSampleBufferDelegate, AVCaptureVideoDataOutputSampleBufferDelegate
{
  private let queue = DispatchQueue(label: "media.movie")
  private let url = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID()).mp4")
  private var capture: AVCaptureSession?
  private var movie: MovieWriter?
  private var observers: [NSObjectProtocol] = []
  private let failed = ModuleCallError.declaredRefusal(
    reason: "Start again with a front camera and a microphone in the foreground.")

  private var now: CMTime { capture?.synchronizationClock?.time ?? .invalid }

  private func perform(_ work: @escaping @Sendable () throws -> Void) async throws {
    try await withCheckedThrowingContinuation { done in
      queue.async { [self] in
        do {
          try work()
          done.resume()
        } catch {
          discard()
          done.resume(throwing: error)
        }
      }
    }
  }

  func start(orientation: UIDeviceOrientation) async throws {
    try await perform { [self] in
      let session = AVCaptureSession()
      capture = session
      session.automaticallyConfiguresApplicationAudioSession = false
      guard
        let camera = AVCaptureDevice.default(
          .builtInWideAngleCamera, for: .video, position: .front),
        let mic = AVCaptureDevice.default(for: .audio)
      else { throw failed }
      try ExactMediaAudioSessions.process.acquire(holder: ObjectIdentifier(self))
      for device in [camera, mic] {
        let input = try AVCaptureDeviceInput(device: device)
        guard session.canAddInput(input) else { throw failed }
        session.addInput(input)
      }
      guard session.canSetSessionPreset(.vga640x480) else { throw failed }
      session.sessionPreset = .vga640x480
      let video = AVCaptureVideoDataOutput()
      let audio = AVCaptureAudioDataOutput()
      for output in [video, audio] as [AVCaptureOutput] {
        guard session.canAddOutput(output) else { throw failed }
        session.addOutput(output)
      }
      video.setSampleBufferDelegate(self, queue: queue)
      audio.setSampleBufferDelegate(self, queue: queue)
      for name in [
        AVCaptureSession.wasInterruptedNotification, AVCaptureSession.runtimeErrorNotification,
      ] {
        observers.append(
          NotificationCenter.default.addObserver(forName: name, object: session, queue: nil) {
            [weak self] _ in self?.cancel()
          })
      }
      if #available(iOS 17, *) {
        let writer = try MovieWriter(url: url)
        let rotation = AVCaptureDevice.RotationCoordinator(device: camera, previewLayer: nil)
        let degrees = rotation.videoRotationAngleForHorizonLevelCapture
        writer.video.transform = CGAffineTransform(rotationAngle: degrees * .pi / 180)
        movie = writer
      } else {
        guard let connection = video.connection(with: .video),
          connection.isVideoOrientationSupported
        else { throw failed }
        switch orientation {
        case .landscapeLeft: connection.videoOrientation = .landscapeRight
        case .landscapeRight: connection.videoOrientation = .landscapeLeft
        case .portraitUpsideDown: connection.videoOrientation = .portraitUpsideDown
        default: connection.videoOrientation = .portrait
        }
        movie = try MovieWriter(url: url, portrait: !orientation.isLandscape)
      }
      session.startRunning()
      guard session.isRunning else { throw failed }
      try movie?.sound.setMuted(false, at: now)
      queue.asyncAfter(
        deadline: .now() + .milliseconds(Int(ExactMediaSession.maxRecordingDurationMs))
      ) {
        [weak self] in self?.discard()
      }
    }
  }

  func captureOutput(
    _ output: AVCaptureOutput, didOutput sample: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    do {
      try movie?.append(sample, video: output is AVCaptureVideoDataOutput, at: now)
    } catch {
      discard()
    }
  }

  func mute(_ muted: Bool) async throws {
    try await perform { [self] in
      guard let movie else { throw failed }
      try movie.sound.setMuted(muted, at: now)
    }
  }

  private func close() {
    for observer in observers { NotificationCenter.default.removeObserver(observer) }
    observers.removeAll()
    capture?.stopRunning()
    capture = nil
    ExactMediaAudioSessions.process.release(holder: ObjectIdentifier(self))
  }

  func cancel() {
    queue.async { [self] in discard() }
  }

  private func discard() {
    guard capture != nil else { return }
    close()
    if movie?.writer.status == .writing { movie?.writer.cancelWriting() }
    movie = nil
    try? FileManager.default.removeItem(at: url)
  }

  func finish(_ session: ExactMediaSession) async throws -> RecordingOutput {
    let encoder: MovieWriter = try await withCheckedThrowingContinuation { done in
      queue.async { [self] in
        guard let movie else { return done.resume(throwing: failed) }
        close()
        self.movie = nil
        done.resume(returning: movie)
      }
    }
    do {
      let duration = try await encoder.finish()
      let path = "app:/tmp/\(url.lastPathComponent)"
      let output = RecordingOutput(
        durationMs: duration,
        fragmentedMp4: ExactMediaSession.topLevelBoxes(of: url).contains("moof"), path: path)
      try session.publish(url, as: path)
      return output
    } catch {
      try? FileManager.default.removeItem(at: url)
      throw error
    }
  }
}
