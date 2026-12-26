import AppKit

/// Draws the `:active` look of the control that is held. The view stays at rest below it, so the
/// control keeps its pointer area, and a change made meanwhile shows on release.
@MainActor struct MacPress {
  private weak var held: SceneControlView?
  private var keyLoss: NSObjectProtocol?

  mutating func hold(_ control: SceneControlView, _ pressed: Bool, _ host: SessionView) {
    release(host)
    guard pressed else { return }
    held = control
    // A dialog or another app can take the window before the button goes up.
    keyLoss = NotificationCenter.default.addObserver(
      forName: NSWindow.didResignKeyNotification, object: control.window, queue: nil
    ) { [weak host] _ in
      MainActor.assumeIsolated { if let host { host.press.release(host) } }
    }
    Self.draw(control, true, on: host, animated: true)
  }

  private mutating func release(_ host: SessionView) {
    if let control = letGo() { Self.draw(control, false, on: host, animated: true) }
  }

  private mutating func letGo() -> SceneControlView? {
    if let keyLoss { NotificationCenter.default.removeObserver(keyLoss) }
    defer { (held, keyLoss) = (nil, nil) }
    return held
  }

  /// A new revision can change the look, or disable the control.
  func refresh(_ host: SessionView) {
    if let held { Self.draw(held, true, on: host, animated: false) }
  }

  /// A reused view starts without the look of the control it showed before.
  mutating func forget(_ control: SceneControlView) {
    if held === control { _ = letGo() }
    for layer in [control.layer, control.fillLayer] {
      for key in [scale, opacity, background] { layer?.removeAnimation(forKey: key) }
    }
  }

  private static func draw(
    _ control: SceneControlView, _ pressed: Bool, on host: SessionView, animated: Bool
  ) {
    guard let layer = control.layer, let snapshot = host.snapshot else { return }
    let id = control.nodeId
    var row: ExactScenePressFeedback? =
      pressed && !control.isDisabled ? snapshot.row(id, .pressfeedback) : nil
    // The row can belong to a control above that names this one as its child.
    if let up = row?.flags, up >> MotionPressFlag.upShift != 0 { row = nil }
    func value<T>(_ flag: UInt32, _ read: (ExactScenePressFeedback) -> T) -> T? {
      row.flatMap { $0.flags & flag != 0 ? read($0) : nil }
    }
    let animated = animated && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    let alpha = value(MotionPressFlag.hasOpacity) {
      let rest = $0.flags & MotionPressFlag.opacityAbsolute != 0 ? 1 : control.alphaValue
      return NSNumber(value: Double($0.opacity) * rest)
    }
    let factor = value(MotionPressFlag.hasScale) { CGFloat($0.scale) }
    let centre = CGPoint(x: control.bounds.midX, y: control.bounds.midY)
    // An outer shadow is a sibling, so it moves and fades with the control.
    for view in [control] + appOuterShadowCarriers(host, id) {
      guard let layer = view.layer else { continue }
      show(alpha, "opacity", opacity, on: layer, animated)
      let point = view.convert(centre, from: control)
      let pose = factor.map { NSValue(caTransform3D: scaled(layer, by: $0, around: point)) }
      show(pose, "transform", scale, on: layer, animated)
    }
    let ground = value(MotionPressFlag.hasBg) {
      packedCGColor(macViewIsDark(control) ? $0.bg_dark : $0.bg_light)
    }
    let fill = control.fillLayer ?? layer
    let path = fill is CAShapeLayer ? "fillColor" : "backgroundColor"
    show(ground, path, background, on: fill, animated)
    // A revision can give the control a fill layer of its own while it is held.
    if fill !== layer { layer.removeAnimation(forKey: background) }
  }

  /// Holds `target` over the layer's own value, or without one lets go of it.
  private static func show(
    _ target: AnyObject?, _ path: String, _ key: String, on layer: CALayer, _ animated: Bool
  ) {
    let running = layer.animation(forKey: key) as? CABasicAnimation
    guard target != nil || running != nil else { return }
    guard target != nil || animated else { return layer.removeAnimation(forKey: key) }
    // A revision that keeps the look leaves its animation running.
    if let target, let end = running?.toValue, CFEqual(end as AnyObject, target) { return }
    let animation = CABasicAnimation(keyPath: path)
    animation.toValue = target ?? layer.value(forKeyPath: path)
    animation.fromValue =
      animated ? (layer.presentation() ?? layer).value(forKeyPath: path) : animation.toValue
    animation.duration = 0.12
    animation.timingFunction = CAMediaTimingFunction(name: .easeOut)
    if target != nil {
      animation.fillMode = .forwards
      animation.isRemovedOnCompletion = false
    }
    layer.add(animation, forKey: key)
  }

  /// The layer's own transform with its content scaled around a point of its bounds.
  private static func scaled(_ layer: CALayer, by factor: CGFloat, around point: CGPoint)
    -> CATransform3D
  {
    let x = point.x - layer.bounds.minX - layer.bounds.width * layer.anchorPoint.x
    let y = point.y - layer.bounds.minY - layer.bounds.height * layer.anchorPoint.y
    var pose = CATransform3DMakeTranslation(x, y, 0)
    pose = CATransform3DScale(pose, factor, factor, 1)
    pose = CATransform3DTranslate(pose, -x, -y, 0)
    return CATransform3DConcat(pose, layer.transform)
  }
}

private let scale = "exact.press.transform"
private let opacity = "exact.press.opacity"
private let background = "exact.press.background"
