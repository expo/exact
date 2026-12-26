import AVFoundation
import ExactAppModules
import UIKit

final class ExactBarcodeScannerModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Scanner.tag: Scanner.factory { _, events in Scanner(events: events) }]
  }
}

private final class Scanner: ExactBarcodeScanner_BarcodeScanner {
  private let picture = Picture()
  private lazy var camera = ScannerCamera(preview: picture.preview)
  private var sightings = Sightings()
  private var active = false
  private var facing = FacingMode.environment
  private var torch = false
  /// The camera that was asked for, or nil.
  private var running: FacingMode?
  /// Tells the answer of this start from the answer of an earlier one.
  private var start = 0

  override var view: ExactNativeView { picture }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    picture.moved = { [weak self] in self?.sync() }
    camera.found = { [weak self] codes in self?.found(codes) }
    camera.failed = { [weak self] message in self?.refuse(.failed, message) }
  }

  override func update(_ props: Props) throws {
    active = props.active ?? true
    facing = props.facing ?? .environment
    torch = props.torch ?? false
    sightings.formats = Set(props.formats ?? BarcodeFormat.allCases)
    sync()
  }

  override func destroy() {
    active = false
    sync()
  }

  private func sync() {
    let wanted = active && picture.window != nil ? facing : nil
    if running != nil, wanted != nil { camera.set(formats: sightings.formats, torch: torch) }
    guard wanted != running else { return }
    running = wanted
    start += 1
    guard let wanted else { return camera.stop() }
    Task { [weak self, start] in
      let allowed = await ScannerCamera.allowed()
      guard let self, start == self.start else { return }
      guard allowed else {
        return refuse(.denied, "Allow the camera for this app in Settings to scan a code.")
      }
      camera.set(formats: sightings.formats, torch: torch)
      sightings.forget()
      if !camera.start(wanted) { refuse(.missing, "This device has no camera.") }
    }
  }

  private func found(_ codes: [Sighting]) {
    guard running != nil else { return }
    let shown = codes.filter { picture.bounds.contains(CGPoint(x: $0.box.midX, y: $0.box.midY)) }
    for code in sightings.arrivals(shown, at: ProcessInfo.processInfo.systemUptime) {
      try? emitDetect(code)
    }
  }

  private func refuse(_ reason: ScannerReason, _ message: String) {
    guard running != nil else { return }
    try? emitUnavailable(ScannerRefusal(reason: reason, message: message))
  }
}

private final class Picture: ExactNativeView {
  override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
  var preview: AVCaptureVideoPreviewLayer { layer as! AVCaptureVideoPreviewLayer }
  var moved: (() -> Void)?

  override func didMoveToWindow() {
    super.didMoveToWindow()
    moved?()
  }

  @available(iOS, deprecated: 17, message: "ScannerCamera follows the rotation.")
  override func layoutSubviews() {
    super.layoutSubviews()
    if #available(iOS 17, *) { return }
    guard let connection = preview.connection, connection.isVideoOrientationSupported else {
      return
    }
    switch window?.windowScene?.interfaceOrientation {
    case .landscapeLeft: connection.videoOrientation = .landscapeLeft
    case .landscapeRight: connection.videoOrientation = .landscapeRight
    case .portraitUpsideDown: connection.videoOrientation = .portraitUpsideDown
    default: connection.videoOrientation = .portrait
    }
  }
}
