@preconcurrency import AVFoundation
import ExactAppModules
import UIKit

import struct ExactModules.CallContext
import enum ExactModules.ModuleCallError

private let unavailable = ModuleCallError.custom(
  code: "CameraUnavailable", message: "Wait for a live picture in one Viewfinder.")

final class PhotoProvider: PhotoBase {
  fileprivate weak var active: Finder?

  override class var views: [String: ExactNativeFactory] {
    [Finder.tag: Finder.factory { owner, events in Finder(owner, events) }]
  }

  func takePhoto(context call: CallContext, args: ExactMedia_TakePhotoArgs) async throws -> String {
    guard call.foreground, let active else { throw unavailable }
    return try await active.capture()
  }
}

private final class Picture: UIImageView {
  var moved: (() -> Void)?
  var preview: AVCaptureVideoPreviewLayer? {
    didSet {
      oldValue?.removeFromSuperlayer()
      if let preview {
        preview.videoGravity = .resizeAspectFill
        layer.addSublayer(preview)
        setNeedsLayout()
      }
    }
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    moved?()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    preview?.frame = bounds
    guard let connection = preview?.connection else { return }
    switch window?.windowScene?.interfaceOrientation {
    case .landscapeLeft: connection.videoOrientation = .landscapeLeft
    case .landscapeRight: connection.videoOrientation = .landscapeRight
    case .portraitUpsideDown: connection.videoOrientation = .portraitUpsideDown
    default: connection.videoOrientation = .portrait
    }
  }
}

private final class Finder: ExactMedia_Viewfinder {
  private weak var owner: PhotoProvider?
  private let picture = Picture()
  private let queue = DispatchQueue(label: "exact.viewfinder")
  private var run: Lens?
  private var active = false
  private var front = false
  private var photo: (id: String, image: UIImage)?
  private var denied = false
  private var taking = false
  override var view: ExactNativeView { picture }

  init(_ owner: PhotoProvider, _ events: ExactNativeEvents) {
    self.owner = owner
    super.init(events: events)
    picture.contentMode = .scaleAspectFill
    picture.clipsToBounds = true
    picture.moved = { [weak self] in self?.sync() }
    for name in [UIScene.didEnterBackgroundNotification, UIScene.didActivateNotification] {
      NotificationCenter.default.addObserver(
        self, selector: #selector(sync), name: name, object: nil)
    }
  }

  override func update(_ props: Props) throws {
    active = props.active ?? true
    front = props.facing == .user
    if let src = props.src, !src.isEmpty {
      guard let photo, photo.id == src else {
        active = false
        sync()
        return try emitUnavailable("expired")
      }
      picture.image = photo.image
    } else if picture.image != nil {
      picture.image = nil
      photo = nil
    }
    sync()
  }

  override func destroy() {
    NotificationCenter.default.removeObserver(self)
    active = false
    sync()
    photo = nil
    picture.image = nil
  }

  @objc private func sync() {
    let state = picture.window?.windowScene?.activationState
    let visible = state == .foregroundActive || state == .foregroundInactive
    let wanted = active && visible && picture.image == nil
    if wanted, run?.front == front { return }
    if owner?.active === self { owner?.active = nil }
    picture.preview = nil
    run?.stop()
    run = nil
    guard wanted else { return }
    let lens = Lens(front: front, queue: queue)
    run = lens
    guard owner?.active == nil else { return refuse("busy") }
    owner?.active = self
    Task { [weak self] in
      let allowed = await AVCaptureDevice.requestAccess(for: .video)
      guard let self, run === lens else { return }
      denied = !allowed
      guard allowed else { return refuse("denied") }
      picture.preview = AVCaptureVideoPreviewLayer(session: lens.session)
      lens.start { [weak self, lens] reason in
        guard let self, run === lens else { return }
        if let reason { return refuse(reason) }
        picture.setNeedsLayout()
      }
    }
  }

  private func refuse(_ reason: String) {
    run?.stop()
    picture.preview = nil
    try? emitUnavailable(reason)
  }

  func capture() async throws -> String {
    if denied { throw ModuleCallError.permissionDenied(detail: "Allow camera access in Settings.") }
    guard !taking, let run, let preview = picture.preview?.connection else { throw unavailable }
    taking = true
    defer { taking = false }
    let orientation = preview.videoOrientation
    let mirrored = preview.isVideoMirrored
    guard let image = await run.still(), self.run === run,
      preview.videoOrientation == orientation, !Task.isCancelled
    else { throw unavailable }
    // Video data output delivers landscape-right pixels. Match the preview, including its mirror.
    let turn: UIImage.Orientation
    switch orientation {
    case .portrait: turn = mirrored ? .leftMirrored : .right
    case .portraitUpsideDown: turn = mirrored ? .rightMirrored : .left
    case .landscapeLeft: turn = mirrored ? .downMirrored : .down
    default: turn = mirrored ? .upMirrored : .up
    }
    let id = UUID().uuidString
    photo = (id, UIImage(cgImage: image, scale: 1, orientation: turn))
    return id
  }
}

/// Each run owns its output and last frame on the camera queue. A switch retires both together.
private final class Lens: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate,
  @unchecked Sendable
{
  let front: Bool
  let session = AVCaptureSession()
  private let queue: DispatchQueue
  private var latest: CVPixelBuffer?

  init(front: Bool, queue: DispatchQueue) {
    self.front = front
    self.queue = queue
  }

  func start(_ report: @escaping @MainActor @Sendable (String?) -> Void) {
    queue.async { [self] in
      guard
        let device = AVCaptureDevice.default(
          .builtInWideAngleCamera, for: .video, position: front ? .front : .back)
      else { return DispatchQueue.main.async { report("missing") } }
      let output = AVCaptureVideoDataOutput()
      guard let input = try? AVCaptureDeviceInput(device: device),
        session.canAddInput(input), session.canAddOutput(output)
      else { return DispatchQueue.main.async { report("failed") } }
      session.addInput(input)
      session.addOutput(output)
      guard let connection = output.connection(with: .video) else {
        return DispatchQueue.main.async { report("failed") }
      }
      connection.videoOrientation = .landscapeRight
      if connection.isVideoMirroringSupported {
        connection.automaticallyAdjustsVideoMirroring = false
        connection.isVideoMirrored = false
      }
      output.alwaysDiscardsLateVideoFrames = true
      output.setSampleBufferDelegate(self, queue: queue)
      session.startRunning()
      let ready = session.isRunning
      DispatchQueue.main.async { report(ready ? nil : "failed") }
    }
  }

  func captureOutput(
    _ output: AVCaptureOutput, didOutput sample: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    latest = sample.imageBuffer
  }

  func still() async -> CGImage? {
    await withCheckedContinuation { reply in
      queue.async { [self] in
        guard session.isRunning, !session.isInterrupted, let latest else {
          return reply.resume(returning: nil)
        }
        let image = CIImage(cvPixelBuffer: latest)
        reply.resume(returning: CIContext().createCGImage(image, from: image.extent))
      }
    }
  }

  func stop() {
    queue.async { [self] in
      session.stopRunning()
      latest = nil
    }
  }
}
