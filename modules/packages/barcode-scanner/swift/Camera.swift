@preconcurrency import AVFoundation
import QuartzCore

/// One camera of the device. Only `queue` starts, stops or configures the session.
final class ScannerCamera: NSObject, AVCaptureMetadataOutputObjectsDelegate, @unchecked Sendable {
  @MainActor var found: (([Sighting]) -> Void)?
  @MainActor var failed: ((String) -> Void)?
  private let preview: AVCaptureVideoPreviewLayer
  private let queue = DispatchQueue(label: "exact.barcode-scanner")
  private let session = AVCaptureSession()
  private let output = AVCaptureMetadataOutput()
  private var device: AVCaptureDevice?
  private var formats: Set<BarcodeFormat> = []
  private var torch = false
  private var wanted = false
  /// The camera that was started last. A picture of the one before can still arrive.
  @MainActor private var current: AVCaptureDevice?
  @MainActor private var rotation: NSObject?
  @MainActor private var level: NSKeyValueObservation?

  @MainActor init(preview: AVCaptureVideoPreviewLayer) {
    self.preview = preview
    super.init()
    preview.session = session
    preview.videoGravity = .resizeAspectFill
    NotificationCenter.default.addObserver(
      self, selector: #selector(stopped), name: .AVCaptureSessionRuntimeError, object: session)
  }

  /// Asks the first time, then answers at once.
  static func allowed() async -> Bool { await AVCaptureDevice.requestAccess(for: .video) }

  func set(formats: Set<BarcodeFormat>, torch: Bool) {
    queue.async { [self] in
      let changed = formats != self.formats
      self.formats = formats
      self.torch = torch
      guard session.isRunning else { return }
      if changed { search() }
      light()
    }
  }

  /// Uses the other camera on a device that lacks this one. Returns false without any.
  @MainActor func start(_ facing: FacingMode) -> Bool {
    let positions: [AVCaptureDevice.Position] =
      facing == .user ? [.front, .back] : [.back, .front]
    let cameras = positions.lazy.compactMap {
      AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: $0)
    }
    guard let camera = cameras.first else { return false }
    current = camera
    queue.async { [self] in
      wanted = true
      do {
        try configure(camera)
        run()
        DispatchQueue.main.async { self.follow(camera) }
      } catch { report(error) }
    }
    return true
  }

  func stop() {
    queue.async { [self] in
      wanted = false
      if session.isRunning { session.stopRunning() }
    }
  }

  private func configure(_ camera: AVCaptureDevice) throws {
    guard device != camera else { return }
    let input = try AVCaptureDeviceInput(device: camera)
    session.beginConfiguration()
    defer { session.commitConfiguration() }
    session.inputs.forEach(session.removeInput)
    device = nil
    guard session.canAddInput(input) else { throw AVError(.sessionNotRunning) }
    session.addInput(input)
    if session.outputs.isEmpty {
      guard session.canAddOutput(output) else { throw AVError(.sessionNotRunning) }
      session.addOutput(output)
      output.setMetadataObjectsDelegate(self, queue: .main)
    }
    device = camera
  }

  private func run() {
    session.startRunning()
    search()
    light()
  }

  /// Each camera has kinds of its own, so a change of camera sets them again.
  private func search() {
    let types = ScannerFormats.types(of: formats, among: output.availableMetadataObjectTypes)
    output.metadataObjectTypes = types
    guard types.isEmpty, !formats.isEmpty else { return }
    DispatchQueue.main.async { self.failed?("This camera cannot read this kind of code.") }
  }

  /// The torch goes out when the session stops, so each start sets it again.
  private func light() {
    guard let device, device.hasTorch, device.isTorchAvailable, device.isTorchActive != torch,
      (try? device.lockForConfiguration()) != nil
    else { return }
    device.torchMode = torch ? .on : .off
    device.unlockForConfiguration()
  }

  private func report(_ error: Error) {
    let message = error.localizedDescription
    DispatchQueue.main.async { self.failed?(message) }
  }

  @objc private func stopped(_ note: Notification) {
    let error = note.userInfo?[AVCaptureSessionErrorKey] as? AVError ?? AVError(.unknown)
    queue.async { [self] in
      guard wanted else { return }
      // After the media services restart, the session keeps its configuration.
      if error.code == .mediaServicesWereReset { run() } else { report(error) }
    }
  }

  /// Keeps the picture upright, also when the device turns by 180 degrees without a layout.
  /// The view does it on iOS 16.
  @MainActor private func follow(_ camera: AVCaptureDevice) {
    guard #available(iOS 17, *) else { return preview.setNeedsLayout() }
    let coordinator = AVCaptureDevice.RotationCoordinator(device: camera, previewLayer: preview)
    level = coordinator.observe(
      \.videoRotationAngleForHorizonLevelPreview, options: .initial
    ) { [weak self] coordinator, _ in
      let angle = coordinator.videoRotationAngleForHorizonLevelPreview
      guard let connection = self?.preview.connection,
        connection.isVideoRotationAngleSupported(angle)
      else { return }
      connection.videoRotationAngle = angle
    }
    rotation = coordinator
  }

  func metadataOutput(
    _ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject],
    from connection: AVCaptureConnection
  ) {
    let input = connection.inputPorts.first?.input as? AVCaptureDeviceInput
    let camera = input?.device.uniqueID
    let codes = objects.compactMap { object -> Sighting? in
      guard let format = ScannerFormats.names[object.type],
        let code = preview.transformedMetadataObject(for: object)
          as? AVMetadataMachineReadableCodeObject,
        let value = code.stringValue
      else { return nil }
      return Sighting(format: format, value: value, box: code.bounds, corners: code.corners)
    }
    // The delegate queue is the main queue.
    MainActor.assumeIsolated {
      if camera == current?.uniqueID { found?(codes) }
    }
  }
}
