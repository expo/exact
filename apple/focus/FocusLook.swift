import UIKit

// A view inherits changes to the control’s tint while the outline is visible.
private final class FocusRing: UIView {
  var followsTint = false

  override func tintColorDidChange() {
    super.tintColorDidChange()
    if followsTint { layer.borderColor = tintColor.cgColor }
  }
}

// Only the control with keyboard paint observes the next touch. A tap anywhere in
// the window ends the indication even if UIKit keeps the same focused item.
@MainActor private final class KeyboardLook: UIGestureRecognizer {
  static let key = unsafeBitCast(KeyboardLook.self, to: UnsafeRawPointer.self)
  weak var host: SessionView?
  weak var control: UIControl?
  let stop: FocusStop
  var pressed: UInt32 = 0
  private var ring: FocusRing?

  init(_ host: SessionView, _ control: UIControl, _ stop: FocusStop) {
    self.host = host
    self.control = control
    self.stop = stop
    super.init(target: nil, action: nil)
    name = "exact.focus"
    cancelsTouchesInView = false
    delaysTouchesEnded = false
    control.window?.addGestureRecognizer(self)
    NotificationCenter.default.addObserver(
      self, selector: #selector(clear), name: UIWindow.didResignKeyNotification, object: view)
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
    state = .failed
    clear()
  }

  @objc func clear() {
    NotificationCenter.default.removeObserver(self)
    view?.removeGestureRecognizer(self)
    ring?.removeFromSuperview()
    guard let host, host.keyboardLook === self else { return }
    host.keyboardLook = nil
    if let control, host.views[stop.id] === control {
      drawHover(host, control, hoverTracking(host, control, nil).entered)
    }
  }

  func outline(_ host: SessionView, _ control: UIControl, _ row: ExactSceneFocusFeedback) {
    guard row.outline_width > 0 else {
      ring?.removeFromSuperview()
      return
    }
    let ring = ring ?? FocusRing()
    self.ring = ring
    let width = CGFloat(row.outline_width)
    let inset = -width - CGFloat(row.outline_offset)
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    ring.frame = control.bounds.insetBy(dx: inset, dy: inset)
    ring.isUserInteractionEnabled = false
    ring.accessibilityElementsHidden = true
    ring.layer.borderWidth = width
    let face = host.layers[stop.id] ?? control.layer
    let radius = face.cornerRadius
    ring.layer.cornerRadius = radius > 0 ? max(0, radius - inset) : 0
    ring.layer.maskedCorners = face.maskedCorners
    ring.layer.cornerCurve = face.cornerCurve
    ring.followsTint = row.outline == 3
    ring.layer.borderColor =
      ring.followsTint
      ? control.tintColor.cgColor
      : host.packedColour(row.outline_light, row.outline_dark, in: control.traitCollection).cgColor
    if ring.superview == nil { control.addSubview(ring) }
    CATransaction.commit()
  }
}

extension SessionView {
  fileprivate var keyboardLook: KeyboardLook? {
    get { objc_getAssociatedObject(self, KeyboardLook.key) as? KeyboardLook }
    set {
      objc_setAssociatedObject(self, KeyboardLook.key, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  override func didUpdateFocus(
    in context: UIFocusUpdateContext, with coordinator: UIFocusAnimationCoordinator
  ) {
    super.didUpdateFocus(in: context, with: coordinator)
    updateKeyboardLook(context.nextFocusedItem, heading: context.focusHeading)
  }

  func updateKeyboardLook(_ next: (any UIFocusItem)?, heading: UIFocusHeading) {
    if let look = keyboardLook, look.control !== next { look.clear() }
    // A focus command or recovery has no heading. Grid commands mark their move explicitly.
    if !heading.isEmpty, next != nil { showKeyboardLook(self) }
  }
}

@MainActor func showKeyboardLook(_ host: SessionView) {
  guard let scene = host.snapshot, let stop = host.focusedControl(scene),
    let control = host.focusView(stop, scene), focusFeedback(scene, stop.id) != nil
  else { return }
  if host.keyboardLook?.stop != stop || host.keyboardLook?.control !== control {
    host.keyboardLook?.clear()
    host.keyboardLook = KeyboardLook(host, control, stop)
  }
  drawHover(host, control, hoverTracking(host, control, nil).entered)
}

@MainActor func refreshKeyboardLook(_ host: SessionView, _ frames: Set<UInt32>) {
  guard let look = host.keyboardLook else { return }
  guard let scene = host.snapshot, let control = look.control,
    host.focusedControl(scene) == look.stop, host.focusView(look.stop, scene) === control
  else { return look.clear() }
  if frames.contains(look.stop.id) {
    drawHover(host, control, hoverTracking(host, control, nil).entered)
  }
}

@MainActor func bindFocusEffect(_ host: SessionView, _ view: UIView, _ id: UInt32) {
  guard let control = view as? UIControl, let scene = host.snapshot else { return }
  if let look = host.keyboardLook, look.control === view, scene.controlStop(id) != look.stop {
    look.clear()
    clearHoverPaint(view.layer)
  }
  let key = KeyboardLook.key
  if let row = focusFeedback(scene, id), row.outline != 0 {
    if let effect = control.focusEffect {
      objc_setAssociatedObject(control, key, effect, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      control.focusEffect = nil
    }
  } else if let saved = objc_getAssociatedObject(control, key) as? UIFocusEffect {
    control.focusEffect = saved
    objc_setAssociatedObject(control, key, nil, .OBJC_ASSOCIATION_ASSIGN)
  }
}

@MainActor func keyboardPress(_ host: SessionView, _ view: UIView, _ press: UInt32?) -> UInt32? {
  guard let look = host.keyboardLook, look.control === view else { return nil }
  if let press { look.pressed = press }
  return look.pressed
}

@MainActor func applyKeyboardLook(
  _ host: SessionView, _ view: UIView, _ id: UInt32, _ row: inout ExactSceneHoverFeedback?
) {
  var flags: UInt32 = 0
  var paint = row ?? ExactSceneHoverFeedback()
  if let look = host.keyboardLook, let control = look.control, control === view,
    let scene = host.snapshot, scene.controlStop(id) == look.stop,
    let focus = focusFeedback(scene, id, &paint)
  {
    flags = focus.flags
    if flags != 0 { row = paint }
    look.outline(host, control, focus)
  }
  #if UNIFORM
    UniformPages.of(host)?.state(.keyed, id, flags != 0, scales: flags & 2 != 0)
  #endif
}
