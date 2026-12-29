import AVFoundation

// Substitute the camera hardware. The provider configures the session and uses a real MP4 writer.
final class AVCaptureDevice: NSObject {
  static let wasDisconnectedNotification = AVFoundation.AVCaptureDevice.wasDisconnectedNotification
  typealias Position = AVFoundation.AVCaptureDevice.Position
  struct RotationCoordinator {
    let device: AVCaptureDevice
    let previewLayer: CALayer?
    var videoRotationAngleForHorizonLevelCapture: CGFloat { device.position == .front ? 0 : 90 }
  }
  struct Rate {
    let minFrameRate = 15.0
    let maxFrameRate: Double
    var minFrameDuration: CMTime { CMTime(value: 1, timescale: Int32(maxFrameRate)) }
    var maxFrameDuration: CMTime { CMTime(value: 1, timescale: 15) }
  }
  final class Format {
    let mediaType: AVMediaType
    let dimensions: CMVideoDimensions
    let videoSupportedFrameRateRanges: [Rate]
    init(
      _ mediaType: AVMediaType = .video, dimensions: CMVideoDimensions,
      videoSupportedFrameRateRanges: [Rate]
    ) {
      self.mediaType = mediaType
      self.dimensions = dimensions
      self.videoSupportedFrameRateRanges = videoSupportedFrameRateRanges
    }
    var formatDescription: Format { self }
    var unsupportedCaptureOutputClasses: [AnyClass] { [] }
  }
  var isConnected = true
  let formats = [
    Format(
      .depthData, dimensions: .init(width: 640, height: 480),
      videoSupportedFrameRateRanges: [Rate(maxFrameRate: 30)]),
    Format(
      dimensions: .init(width: 640, height: 480),
      videoSupportedFrameRateRanges: [Rate(maxFrameRate: 25)]),
    Format(
      dimensions: .init(width: 640, height: 480),
      videoSupportedFrameRateRanges: [Rate(maxFrameRate: 30)]),
    Format(
      dimensions: .init(width: 1280, height: 720),
      videoSupportedFrameRateRanges: [Rate(maxFrameRate: 60)]),
  ]
  let position: Position
  weak var session: AVCaptureSession?
  var activeFormat: Format? {
    didSet {
      #if os(iOS)
        if activeFormat !== oldValue { session?.sessionPreset = .inputPriority }
      #endif
    }
  }
  var activeVideoMinFrameDuration = CMTime.invalid
  var activeVideoMaxFrameDuration = CMTime.invalid
  init(_ position: Position) { self.position = position }
  private(set) var locked = false
  func lockForConfiguration() throws { locked = true }
  func unlockForConfiguration() { locked = false }
  static func `default`(
    _ type: AVFoundation.AVCaptureDevice.DeviceType, for media: AVMediaType, position: Position
  ) -> AVCaptureDevice? {
    #if os(macOS)
      position == .front ? AVCaptureDevice(.front) : nil
    #else
      AVCaptureDevice(position)
    #endif
  }
  #if os(macOS)
    struct DiscoverySession {
      let devices: [AVCaptureDevice]
      init(
        deviceTypes: [AVFoundation.AVCaptureDevice.DeviceType], mediaType: AVMediaType,
        position: Position
      ) {
        devices =
          deviceTypes.contains(.external) && deviceTypes.contains(.continuityCamera)
            && deviceTypes.contains(.builtInWideAngleCamera) && position == .back
          ? [AVCaptureDevice(.back)] : []
      }
    }
  #endif
  static func `default`(for media: AVMediaType) -> AVCaptureDevice? {
    media == .audio ? AVCaptureDevice(.unspecified) : AVCaptureDevice(.front)
  }
}

final class AVCaptureDeviceInput {
  let device: AVCaptureDevice
  init(device: AVCaptureDevice) throws { self.device = device }
}

final class AVCaptureConnection: NSObject {
  var videoRotationAngle: CGFloat = 0
  enum Orientation { case portrait, landscapeRight }
  var videoOrientation = Orientation.portrait
}

@objc protocol AVCaptureVideoDataOutputSampleBufferDelegate: AnyObject {
  @objc optional func captureOutput(
    _ output: AVCaptureOutput, didOutput sample: CMSampleBuffer,
    from connection: AVCaptureConnection)
}
protocol AVCaptureAudioDataOutputSampleBufferDelegate {}

class AVCaptureOutput: NSObject {
  weak var sampleBufferDelegate: AVCaptureVideoDataOutputSampleBufferDelegate?
  func setSampleBufferDelegate(
    _ delegate: AVCaptureVideoDataOutputSampleBufferDelegate?, queue: DispatchQueue
  ) {
    dispatchPrecondition(condition: .onQueue(queue))
    sampleBufferDelegate = delegate
  }
}
final class AVCaptureVideoDataOutput: AVCaptureOutput {
  var availableVideoPixelFormatTypes = [kCVPixelFormatType_32BGRA]
  let link = AVCaptureConnection()
  func connection(with type: AVMediaType) -> AVCaptureConnection? { link }
}
final class AVCaptureAudioDataOutput: AVCaptureOutput {
  var audioSettings: [String: Any] = [:]
}

final class AVCaptureSession: NSObject, @unchecked Sendable {
  static let wasInterruptedNotification = AVFoundation.AVCaptureSession.wasInterruptedNotification
  static let runtimeErrorNotification = AVFoundation.AVCaptureSession.runtimeErrorNotification
  static let didStopRunningNotification = AVFoundation.AVCaptureSession.didStopRunningNotification

  var inputs: [AnyObject] = []
  var outputs: [AVCaptureOutput] = []
  enum Preset { case high, inputPriority }
  var sessionPreset = Preset.high
  var automaticallyConfiguresApplicationAudioSession = true
  var isRunning = false
  func beginConfiguration() {}
  func commitConfiguration() {
    #if os(iOS)
      guard sessionPreset == .high, let input = inputs.first as? AVCaptureDeviceInput else {
        return
      }
      input.device.activeVideoMinFrameDuration = CMTime(value: 1, timescale: 30)
      input.device.activeVideoMaxFrameDuration = input.device.activeVideoMinFrameDuration
    #endif
  }
  func canSetSessionPreset(_ preset: Preset) -> Bool { true }
  func canAddInput(_ input: AVCaptureDeviceInput) -> Bool { true }
  func canAddOutput(_ output: AVCaptureOutput) -> Bool { true }
  func addInput(_ input: AVCaptureDeviceInput) {
    inputs.append(input)
    input.device.session = self
  }
  func removeInput(_ input: AVCaptureDeviceInput) { inputs.removeAll { $0 === input } }
  func addOutput(_ output: AVCaptureOutput) { outputs.append(output) }
  func removeOutput(_ output: AVCaptureOutput) { outputs.removeAll { $0 === output } }
  var scenario: UInt64 = 0
  func startRunning() {
    isRunning = true
    #if os(macOS)
      let input = (inputs[0] as! AVCaptureDeviceInput).device
      if !input.locked { input.activeFormat = input.formats.first }
    #endif
    switch scenario {
    case 5:
      let camera = (inputs[0] as! AVCaptureDeviceInput).device
      camera.activeVideoMinFrameDuration = CMTime(value: 1001, timescale: 30000)
      camera.activeVideoMaxFrameDuration = camera.activeVideoMinFrameDuration
    case 15, 16:
      let device = (inputs[Int(scenario - 15)] as! AVCaptureDeviceInput).device
      device.isConnected = false
      NotificationCenter.default.post(
        name: AVCaptureDevice.wasDisconnectedNotification, object: device)
    case 19:
      (outputs[0] as! AVCaptureVideoDataOutput).availableVideoPixelFormatTypes = []
    case 17, 18:
      let camera = (inputs[0] as! AVCaptureDeviceInput).device
      if scenario == 17 {
        camera.activeFormat = camera.formats.last
      } else {
        camera.activeVideoMinFrameDuration = CMTime(value: 1, timescale: 25)
      }
    default: break
    }
  }
  func stopRunning() {
    isRunning = false
    NotificationCenter.default.post(name: Self.didStopRunningNotification, object: self)
  }
}
