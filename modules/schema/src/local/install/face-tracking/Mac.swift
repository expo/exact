import AVFoundation
import ExactAppModules
import ExactModules
import Vision
import simd

final class FaceTrackingModule: ExactModule {
  private let queue = DispatchQueue(label: "face-tracking")
  private var reader: FaceReader?
  private var generation = 0
  private var closed = false
  private var waiters: [CheckedContinuation<Bool, Error>]?
  private(set) var latest: (time: Double, values: SIMD64<Float>)?

  func startFaceTracking(
    context call: CallContext, args: LocalFaceTracking_StartFaceTrackingArgs
  ) async throws -> Bool {
    guard !closed else { return false }
    if waiters != nil {
      return try await withCheckedThrowingContinuation { waiters?.append($0) }
    }
    if reader != nil { return true }
    waiters = []
    let ticket = generation
    do {
      let allowed = try await context.request(.camera, for: call)
      guard generation == ticket else { return false }
      try Task.checkCancellation()
      guard allowed else {
        finish(.success(false))
        return false
      }
      let capture = FaceReader(owner: self, queue: queue)
      reader = capture
      let running = await capture.start()
      guard generation == ticket else { return false }
      try Task.checkCancellation()
      if !running { stop() } else { finish(.success(true)) }
      return running
    } catch {
      guard generation == ticket else { return false }
      finish(.failure(error))
      stop()
      throw error
    }
  }

  private func finish(_ result: Result<Bool, Error>) {
    let pending = waiters
    waiters = nil
    for waiter in pending ?? [] { waiter.resume(with: result) }
  }

  func stopFaceTracking(context: CallContext, args: LocalFaceTracking_StopFaceTrackingArgs)
    async throws
  {
    stop()
  }

  override func destroy() {
    closed = true
    stop()
  }

  private func stop() {
    generation += 1
    finish(.success(false))
    reader?.stop()
    reader = nil
    if latest != nil { receive(nil, at: latest?.time ?? 0) }
  }

  fileprivate func failed(_ source: FaceReader) {
    if reader === source { stop() }
  }

  fileprivate func frame(_ source: FaceReader, _ values: SIMD64<Float>?, at time: Double) {
    guard reader === source, waiters == nil, values != nil || latest != nil else { return }
    receive(values, at: time)
  }

  private func receive(_ values: SIMD64<Float>?, at time: Double) {
    latest = values.map { (time, $0) }
  }
}

// Session changes and Vision share a serial queue. Only the main actor touches the owner.
private final class FaceReader: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate,
  @unchecked Sendable
{
  @MainActor weak var owner: FaceTrackingModule?
  private let queue: DispatchQueue
  private let session = AVCaptureSession()
  private let output = AVCaptureVideoDataOutput()
  private var observers: [NSObjectProtocol] = []

  @MainActor init(owner: FaceTrackingModule, queue: DispatchQueue) {
    self.owner = owner
    self.queue = queue
  }

  @MainActor func start() async -> Bool {
    await withCheckedContinuation { reply in
      queue.async { [self] in
        guard let device = AVCaptureDevice.default(for: .video),
          let input = try? AVCaptureDeviceInput(device: device), session.canAddInput(input)
        else { return reply.resume(returning: false) }
        session.beginConfiguration()
        session.addInput(input)
        if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }
        guard session.canAddOutput(output) else {
          session.removeInput(input)
          session.commitConfiguration()
          return reply.resume(returning: false)
        }
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: queue)
        session.addOutput(output)
        if let connection = output.connection(with: .video), connection.isVideoMirroringSupported {
          connection.automaticallyAdjustsVideoMirroring = false
          connection.isVideoMirrored = false
        }
        session.commitConfiguration()
        // Cap at 60 fps within a supported range, preserving slower fractional rates.
        let limit = CMTime(value: 1, timescale: 60)
        let range = device.activeFormat.videoSupportedFrameRateRanges
          .filter { $0.maxFrameDuration >= limit }
          .min { $0.minFrameDuration < $1.minFrameDuration }
        observe(AVCaptureDevice.wasDisconnectedNotification, on: device)
        observe(AVCaptureSession.runtimeErrorNotification, on: session)
        observe(AVCaptureSession.wasInterruptedNotification, on: session)
        observe(AVCaptureSession.didStopRunningNotification, on: session)
        if let range, (try? device.lockForConfiguration()) != nil {
          // Keep the lock through startup because macOS can reconfigure the format then.
          defer { device.unlockForConfiguration() }
          device.activeVideoMaxFrameDuration = range.maxFrameDuration
          device.activeVideoMinFrameDuration = max(limit, range.minFrameDuration)
          session.startRunning()
        } else {
          session.startRunning()
        }
        reply.resume(returning: session.isRunning)
      }
    }
  }

  private func observe(_ name: Notification.Name, on object: AnyObject) {
    observers.append(
      NotificationCenter.default.addObserver(forName: name, object: object, queue: nil) {
        [weak self] _ in
        DispatchQueue.main.async { [weak self] in
          if let self { self.owner?.failed(self) }
        }
      })
  }

  func stop() {
    queue.async { [self] in
      for observer in observers { NotificationCenter.default.removeObserver(observer) }
      observers.removeAll()
      output.setSampleBufferDelegate(nil, queue: nil)
      session.stopRunning()
    }
  }

  // A busy renderer gets the newest frame without holding up camera shutdown.
  private let lock = NSLock()
  private var pending: (SIMD64<Float>?, Double)?

  fileprivate func deliver(_ values: SIMD64<Float>?, at time: Double) {
    let schedule = lock.withLock {
      let empty = pending == nil
      pending = (values, time)
      return empty
    }
    guard schedule else { return }
    DispatchQueue.main.async { [self] in
      let (sample, timestamp) = lock.withLock {
        defer { pending = nil }
        return pending!
      }
      owner?.frame(self, sample, at: timestamp)
    }
  }

  func captureOutput(
    _ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    guard let image = buffer.imageBuffer else { return }
    let time = buffer.presentationTimeStamp.seconds
    let size = CGSize(width: CVPixelBufferGetWidth(image), height: CVPixelBufferGetHeight(image))
    let handler = VNImageRequestHandler(cvPixelBuffer: image)
    do {
      let values = try FaceFrame.detect(handler, size: size)
      deliver(values, at: time)
    } catch {
      DispatchQueue.main.async { self.owner?.failed(self) }
    }
  }
}

private struct FaceFrame {
  let rightEye: CGRect
  let leftEye: CGRect
  let lips: CGRect
  var mouth = CGRect.null
  var rightBrow = CGRect.null
  var leftBrow = CGRect.null
  var yaw: Float = 0
  var pitch: Float = 0
  var roll: Float = 0

  static func detect(_ handler: VNImageRequestHandler, size: CGSize) throws -> SIMD64<Float>? {
    // The landmarks-only detector rounds yaw to 45 degrees and omits pitch.
    let faces = VNDetectFaceRectanglesRequest()
    try handler.perform([faces])
    func area(_ face: VNFaceObservation) -> CGFloat {
      face.boundingBox.width * face.boundingBox.height
    }
    guard let face = faces.results?.max(by: { area($0) < area($1) }) else { return nil }
    let request = VNDetectFaceLandmarksRequest()
    request.inputFaceObservations = [face]
    try handler.perform([request])
    guard let marks = request.results?.first?.landmarks else { return nil }
    let roll = face.roll?.floatValue ?? 0
    let level = CGAffineTransform(rotationAngle: -CGFloat(roll))
    func bounds(_ region: VNFaceLandmarkRegion2D?) -> CGRect {
      guard let region else { return .null }
      return region.pointsInImage(imageSize: size).reduce(CGRect.null) {
        $0.union(CGRect(origin: $1.applying(level), size: .zero))
      }
    }
    // In an unmirrored frame the person's right eye is on the image's left.
    return FaceFrame(
      rightEye: bounds(marks.leftEye), leftEye: bounds(marks.rightEye),
      lips: bounds(marks.innerLips), mouth: bounds(marks.outerLips),
      rightBrow: bounds(marks.leftEyebrow), leftBrow: bounds(marks.rightEyebrow),
      yaw: face.yaw?.floatValue ?? 0, pitch: face.pitch?.floatValue ?? 0, roll: roll
    ).values
  }

  var values: SIMD64<Float> {
    var sample = SIMD64<Float>.zero
    func weight(_ ratio: CGFloat) -> Float {
      ratio.isFinite ? Float(min(1, max(0, ratio))) : 0
    }
    // Ratios keep the neutral ranges independent of distance to the camera.
    for (side, eye, brow) in [(0, leftEye, leftBrow), (1, rightEye, rightBrow)] where eye.width > 0
    {
      let opening = eye.height / eye.width
      sample[8 + side] = weight((0.25 - opening) / 0.16)
      sample[20 + side] = weight((opening - 0.32) / 0.16)
      if !brow.isNull {
        let height = (brow.midY - eye.midY) / eye.width
        sample[side] = weight((0.45 - height) / 0.25)
        sample[3 + side] = weight((height - 0.65) / 0.35)
      }
    }
    if lips.width > 0 { sample[24] = weight((lips.height / lips.width - 0.04) / 0.45) }
    let span = leftEye.midX - rightEye.midX
    if span > 0 && !mouth.isNull {
      let width = mouth.width / span
      sample[37] = weight((0.75 - width) / 0.3)
      sample[45] = weight((width - 0.95) / 0.35)
      sample[46] = sample[45]
    }
    let rotation =
      (simd_quatf(angle: roll, axis: [0, 0, 1])
      * simd_quatf(angle: yaw, axis: [0, 1, 0])
      * simd_quatf(angle: pitch, axis: [1, 0, 0])).normalized.vector
    sample[55] = 1
    if (0..<4).allSatisfy({ rotation[$0].isFinite }) {
      for i in 0..<4 { sample[52 + i] = rotation[i] }
    }
    sample[59] = 1
    sample[63] = 1
    return sample
  }
}
