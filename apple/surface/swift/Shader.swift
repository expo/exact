/// The host sizes the drawable. The frame thread checks all arguments and publishes ShaderState.
@MainActor
final class ShaderPicture: NSObject {
  struct Clock {
    private(set) var at = 0.0
    private(set) var time = 0.0
    private(set) var rate = 0.0

    mutating func set(_ next: Double, at now: Double) {
      guard next != rate else { return }
      time += (now - at) * rate
      at = now
      rate = next
    }
  }

  private var clock = Clock()
  private var rate = 1.0
  private var dirty = true
  private var arguments = [UInt8]()
  private weak var view: SurfaceView?
  private var visible: Bool?
  private var inactive = false
  private var observations = [NSKeyValueObservation]()

  private func listen(
    _ name: Notification.Name, _ object: Any? = nil,
    center: NotificationCenter = .default
  ) {
    center.addObserver(self, selector: #selector(refresh), name: name, object: object)
  }

  private func observe(_ view: SurfaceView) {
    self.view = view
    observations.append(
      view.observe(\.window) { [weak self] _, _ in
        MainActor.assumeIsolated { self?.refresh() }
      })
    var parent = view.superview
    while let ancestor = parent {
      observations.append(
        ancestor.observe(\.bounds) { [weak self] _, _ in
          MainActor.assumeIsolated { self?.refresh() }
        })
      observations.append(
        ancestor.observe(\.isHidden) { [weak self] _, _ in
          MainActor.assumeIsolated { self?.refresh() }
        })
      parent = ancestor.superview
    }
    #if os(macOS)
      listen(NSApplication.didResignActiveNotification)
      listen(NSApplication.didBecomeActiveNotification)
      listen(NSWindow.didChangeOcclusionStateNotification, view.window)
      listen(
        NSWorkspace.accessibilityDisplayOptionsDidChangeNotification,
        center: NSWorkspace.shared.notificationCenter)
    #else
      listen(UIScene.willDeactivateNotification, view.window?.windowScene)
      listen(UIScene.didActivateNotification, view.window?.windowScene)
      listen(UIAccessibility.reduceMotionStatusDidChangeNotification)
    #endif
  }

  @objc private func refresh(_ notification: Notification? = nil) {
    guard let view, let handle = view.handle else { return }
    #if os(macOS)
      let shown =
        view.windowVisible
        && !view.isHiddenOrHasHiddenAncestor && view.bounds.intersects(view.visibleRect)
      let active = NSApp.isActive
      let reduced = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    #else
      var rect = view.bounds
      var current: UIView? = view
      while let child = current {
        if child.isHidden || child.alpha == 0 { rect = .null }
        guard let parent = child.superview else { break }
        rect = child.convert(rect, to: parent)
        if parent.clipsToBounds || parent === view.window {
          rect = rect.intersection(parent.bounds)
        }
        current = parent
      }
      let shown = view.window != nil && !rect.isEmpty
      if notification?.name == UIScene.willDeactivateNotification { inactive = true }
      if notification?.name == UIScene.didActivateNotification { inactive = false }
      let active = !inactive && view.window?.windowScene?.activationState == .foregroundActive
      let reduced = UIAccessibility.isReduceMotionEnabled
    #endif
    // Hide before posting the paused binding. On return, bind before waking the frame thread.
    if !shown && visible != false {
      visible = false
      exact_world_set_visible(handle, false)
    }
    defer {
      if shown && visible != true {
        visible = true
        exact_world_set_visible(handle, true)
      }
    }
    let next = shown && active && !reduced ? rate : 0
    guard next != clock.rate || dirty else { return }
    dirty = false
    clock.set(next, at: CACurrentMediaTime())
    var bytes = arguments
    bytes += [6, 0, 0, 0] + "$clock".utf8
    bytes += [4, 0, 0, 0] + "list".utf8
    bytes += [24, 0, 0, 0]
    for number in [clock.at, clock.time, clock.rate] {
      withUnsafeBytes(of: number) { bytes.append(contentsOf: $0) }
    }
    exact_world_set_args(handle, bytes, bytes.count)
  }

  private(set) var scale: CGFloat = 1

  static func matches(_ name: String) -> Bool { name.hasPrefix(SessionView.shaderPrefix) }

  func bind(_ view: SurfaceView, _ args: UnsafePointer<UInt8>, _ count: Int) {
    guard view.isShader else { return }
    var bytes = UnsafeRawBufferPointer(start: args, count: count)
    // Args::read prefixes each field with its byte count.
    func field() -> UnsafeRawBufferPointer? {
      guard bytes.count >= 4 else { return nil }
      let size = Int(UInt32(littleEndian: bytes.loadUnaligned(as: UInt32.self)))
      guard size <= bytes.count - 4 else { return nil }
      defer { bytes = UnsafeRawBufferPointer(rebasing: bytes[(4 + size)...]) }
      return UnsafeRawBufferPointer(rebasing: bytes[4..<(4 + size)])
    }
    let previousScale = scale
    var opaque = true
    while let name = field(), let type = field(), let value = field() {
      if name.elementsEqual("alphaMode".utf8), type.elementsEqual("string".utf8) {
        opaque = !value.elementsEqual("premultiplied".utf8)
      }
      if name.elementsEqual("playbackRate".utf8), type.elementsEqual("number".utf8),
        value.count == 8
      {
        let next = Double(bitPattern: UInt64(littleEndian: value.loadUnaligned(as: UInt64.self)))
        if next >= 0, next.isFinite { rate = next }
      }
      if name.elementsEqual("renderScale".utf8), type.elementsEqual("number".utf8), value.count == 8
      {
        let ratio = Double(bitPattern: UInt64(littleEndian: value.loadUnaligned(as: UInt64.self)))
        if ratio > 0, ratio <= 1 {
          scale = max(CGFloat(ratio), CGFloat(Float.leastNormalMagnitude))
        }
      }
    }
    view.shaderLayer?.isOpaque = opaque
    guard view.handle != nil else { return }
    if previousScale != scale { view.updateDrawable() }
    if self.view == nil { observe(view) }
    let buffer = UnsafeBufferPointer(start: args, count: count)
    if !arguments.elementsEqual(buffer) {
      arguments = Array(buffer)
      dirty = true
    }
    refresh()
  }

  func failed(_ view: SurfaceView, _ reason: String) {
    guard view.isShader else { return }
    view.shaderLayer?.isOpaque = false
    view.shaderLayer?.contents = nil
    if let data = try? JSONSerialization.data(withJSONObject: ["ready": false, "error": reason]) {
      view.onRecord?(String(decoding: data, as: UTF8.self))
    }
  }
}
