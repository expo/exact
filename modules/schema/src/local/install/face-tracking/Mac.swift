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
  private var waiters: [Waiter] = []
  private var opening: Task<Void, Never>?
  private(set) var latest: (time: Double, values: SIMD64<Float>)?

  func startFaceTracking(
    context call: CallContext, args: LocalFaceTracking_StartFaceTrackingArgs
  ) async throws -> Bool {
    guard !closed else { return false }
    if opening == nil && reader != nil { return true }
    return try await join(call)
  }

  private func beginCapture() async throws -> Bool {
    let capture = FaceReader(owner: self, queue: queue)
    reader = capture
    let running = await capture.start()
    try Task.checkCancellation()
    return running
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
    guard reader === source, opening == nil, values != nil || latest != nil else { return }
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
  private var tracker = FaceTracker()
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
    do {
      let values = try tracker.detect(image)
      deliver(values, at: time)
    } catch {
      DispatchQueue.main.async { self.owner?.failed(self) }
    }
  }
}

private func area(_ box: CGRect) -> CGFloat { box.width * box.height }

private struct FaceTracker {
  private var previousBox = CGRect.null
  private var left = SIMD4<Float>(0, 0, 0, 1)
  private var right = SIMD4<Float>(0, 0, 0, 1)

  mutating func detect(_ image: CVPixelBuffer) throws -> SIMD64<Float>? {
    let size = CGSize(width: CVPixelBufferGetWidth(image), height: CVPixelBufferGetHeight(image))
    let face = try FaceFrame.detect(VNImageRequestHandler(cvPixelBuffer: image), size: size)
    guard let face else {
      self = FaceTracker()
      return nil
    }
    return sample(face, image: image)
  }

  mutating func sample(_ face: FaceFrame, image: CVPixelBuffer? = nil) -> SIMD64<Float> {
    // The largest face can change without an empty frame. Carry a blink
    // forward only if the overlap covers at least half of each face box.
    let box = face.boundingBox
    if area(previousBox.intersection(box)) < max(area(previousBox), area(box)) / 2 {
      self = FaceTracker()
    }
    previousBox = box
    var values = face.weightsAndHead
    let restore = CGAffineTransform(rotationAngle: CGFloat(face.roll))
    func turn(_ eye: CGRect, _ pupil: CGPoint?, previous: SIMD4<Float>) -> SIMD4<Float> {
      guard eye.width > 0, let pupil, eye.contains(pupil) else { return previous }
      var down = (eye.midY - pupil.y) / eye.width
      var right = (pupil.x - eye.midX) / eye.width
      // Vision's pupil follows the lids vertically. Measure the shift of
      // the whites inside the opening for pitch. Across the eye, the pupil
      // and whites move apart, so use half their separation for yaw.
      if let image, let white = whites(image, eye, restore) {
        // A bright patch outside the opening can be skin over a closed eye.
        guard eye.contains(white) else { return previous }
        down = (white.y - eye.midY) / eye.width * 0.9
        right = (pupil.x - white.x) / eye.width * 0.5
      }
      guard down.isFinite, right.isFinite else { return previous }
      // As on Android, use fractions of eye width as half-angle tangents.
      func limit(_ value: CGFloat) -> Float { Float(min(0.3, max(-0.3, value))) }
      return simd_normalize(SIMD4(limit(down), limit(right), 0, 1))
    }
    left = turn(face.leftEye, face.leftPupil, previous: left)
    right = turn(face.rightEye, face.rightPupil, previous: right)
    for i in 0..<4 {
      values[56 + i] = left[i]
      values[60 + i] = right[i]
    }
    return values
  }

  // Sample a fixed grid in the leveled eye. Vision counts up from the
  // bottom of the picture, while pixel buffer rows start at the top.
  private func whites(_ image: CVPixelBuffer, _ eye: CGRect, _ restore: CGAffineTransform)
    -> CGPoint?
  {
    guard CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else { return nil }
    defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
    let width = CVPixelBufferGetWidth(image)
    let height = CVPixelBufferGetHeight(image)
    let step: Int
    let channel: Int
    switch CVPixelBufferGetPixelFormatType(image) {
    case kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
      kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange:
      // Vision's image coordinates must address a full-resolution luma plane.
      guard CVPixelBufferGetPlaneCount(image) > 0,
        CVPixelBufferGetWidthOfPlane(image, 0) == width,
        CVPixelBufferGetHeightOfPlane(image, 0) == height
      else { return nil }
      (step, channel) = (1, 0)
    case kCVPixelFormatType_422YpCbCr8:
      (step, channel) = (2, 1)
    case kCVPixelFormatType_32BGRA:
      (step, channel) = (4, 1)
    default: return nil
    }
    let base =
      step == 1 ? CVPixelBufferGetBaseAddressOfPlane(image, 0) : CVPixelBufferGetBaseAddress(image)
    guard let base else { return nil }
    let row =
      step == 1 ? CVPixelBufferGetBytesPerRowOfPlane(image, 0) : CVPixelBufferGetBytesPerRow(image)
    guard width > 0, row / step >= width, height <= Int.max / row else { return nil }
    let columns = 21
    let rows = 11
    let unit = eye.width / CGFloat(columns - 1)
    func x(_ i: Int) -> Int { i % columns - columns / 2 }
    func y(_ i: Int) -> Int { i / columns - rows / 2 }
    return withUnsafeTemporaryAllocation(of: UInt8.self, capacity: columns * rows) { pixels in
      var sum = 0
      var peak = 0
      for i in pixels.indices {
        let point = CGPoint(
          x: eye.midX + CGFloat(x(i)) * unit, y: eye.midY + CGFloat(y(i)) * unit
        ).applying(restore)
        guard point.x >= 0, point.x < CGFloat(width), point.y >= 0, point.y < CGFloat(height) else {
          return nil
        }
        let offset = (height - 1 - Int(point.y)) * row + Int(point.x) * step + channel
        let value = base.load(fromByteOffset: offset, as: UInt8.self)
        pixels[i] = value
        sum += Int(value)
        peak = max(peak, Int(value))
      }
      let mean = sum / pixels.count
      guard peak - mean >= 12 else { return nil }
      let threshold = (mean + peak) / 2
      var sumX = 0
      var sumY = 0
      var total = 0
      for i in pixels.indices {
        let weight = max(0, Int(pixels[i]) - threshold)
        sumX += weight * x(i)
        sumY += weight * y(i)
        total += weight
      }
      return CGPoint(
        x: eye.midX + CGFloat(sumX) * unit / CGFloat(total),
        y: eye.midY + CGFloat(sumY) * unit / CGFloat(total))
    }
  }
}

private struct FaceFrame {
  let rightEye: CGRect
  let leftEye: CGRect
  let lips: CGRect
  var boundingBox = CGRect.null
  var mouth = CGRect.null
  var rightBrow: [CGPoint] = []
  var leftBrow: [CGPoint] = []
  var rightPupil: CGPoint?
  var leftPupil: CGPoint?
  var yaw: Float = 0
  var pitch: Float = 0
  var roll: Float = 0

  static func detect(_ handler: VNImageRequestHandler, size: CGSize) throws -> FaceFrame? {
    // The landmarks-only detector rounds yaw to 45 degrees and omits pitch.
    let faces = VNDetectFaceRectanglesRequest()
    try handler.perform([faces])
    guard let face = faces.results?.max(by: { area($0.boundingBox) < area($1.boundingBox) }) else {
      return nil
    }
    let request = VNDetectFaceLandmarksRequest()
    request.inputFaceObservations = [face]
    try handler.perform([request])
    guard let marks = request.results?.first?.landmarks else { return nil }
    let roll = face.roll?.floatValue ?? 0
    let level = CGAffineTransform(rotationAngle: -CGFloat(roll))
    func points(_ region: VNFaceLandmarkRegion2D?) -> [CGPoint] {
      var points = region?.pointsInImage(imageSize: size) ?? []
      for index in points.indices { points[index] = points[index].applying(level) }
      return points
    }
    // A sloping closed lid can have a tall bounding box. Ignore the
    // pupil when the average lid gap is below a tenth of the eye width.
    func eye(_ outline: VNFaceLandmarkRegion2D?, _ pupil: VNFaceLandmarkRegion2D?) -> (
      CGRect, CGPoint?
    ) {
      let contour = points(outline)
      let box = bounds(contour)
      guard var previous = contour.last else { return (box, nil) }
      var twiceArea: CGFloat = 0
      for point in contour {
        twiceArea += previous.x * point.y - point.x * previous.y
        previous = point
      }
      return (box, abs(twiceArea) >= 0.2 * box.width * box.width ? points(pupil).first : nil)
    }
    // In an unmirrored frame the person's right eye is on the image's left.
    let (right, rightPupil) = eye(marks.leftEye, marks.leftPupil)
    let (left, leftPupil) = eye(marks.rightEye, marks.rightPupil)
    return FaceFrame(
      rightEye: right, leftEye: left,
      lips: bounds(points(marks.innerLips)), boundingBox: face.boundingBox,
      mouth: bounds(points(marks.outerLips)),
      rightBrow: points(marks.leftEyebrow), leftBrow: points(marks.rightEyebrow),
      rightPupil: rightPupil, leftPupil: leftPupil,
      yaw: face.yaw?.floatValue ?? 0, pitch: face.pitch?.floatValue ?? 0, roll: roll
    )
  }

  private static func bounds(_ points: some Sequence<CGPoint>) -> CGRect {
    points.reduce(CGRect.null) { $0.union(CGRect(origin: $1, size: .zero)) }
  }

  var weightsAndHead: SIMD64<Float> {
    var sample = SIMD64<Float>.zero
    func weight(_ ratio: CGFloat) -> Float {
      ratio.isFinite ? Float(min(1, max(0, ratio))) : 0
    }
    // Ratios keep the neutral ranges independent of distance to the camera.
    var innerLift: CGFloat = 0
    var brows = 0
    for (side, eye, points) in [(0, leftEye, leftBrow), (1, rightEye, rightBrow)]
    where eye.width > 0 {
      let opening = eye.height / eye.width
      sample[8 + side] = weight((0.25 - opening) / 0.16)
      sample[20 + side] = weight((opening - 0.32) / 0.16)
      let brow = Self.bounds(points)
      if brow.width > 0 {
        // Measure the inner edge separately from the height of the whole brow.
        let inner = points.lazy.filter {
          side == 0 ? $0.x < brow.minX + brow.width / 3 : $0.x > brow.maxX - brow.width / 3
        }
        let lift = (Self.bounds(inner).midY - eye.midY) / eye.width
        innerLift += lift / 2
        brows += 1
        let height = (brow.midY - eye.midY) / eye.width
        sample[side] = weight((0.45 - height) / 0.25)
        sample[3 + side] = weight((height - 0.65) / 0.35)
      }
    }
    if brows == 2 {
      sample[2] = weight((innerLift - 0.9) / 0.35)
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
    return sample
  }
}
