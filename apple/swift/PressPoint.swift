@MainActor func pressSelector(_: SessionView) -> Selector {
  #selector(SessionView.pointPress(_:event:))
}

extension SessionView {
  @objc func pointPress(_ control: UIControl, event: UIEvent?) {
    guard let event,
      let touch = event.allTouches?.first(where: {
        $0.phase == .ended && $0.view?.isDescendant(of: control) == true
      })
    else { return press(control) }
    let p = touch.location(in: control.window)
    let local = touch.location(in: control)
    let flags = event.modifierFlags
    let mask =
      (flags.contains(.shift) ? 1 : 0) | (flags.contains(.control) ? 2 : 0)
      | (flags.contains(.alternate) ? 4 : 0) | (flags.contains(.command) ? 8 : 0)
    let x = local.x - control.bounds.minX
    let y = local.y - control.bounds.minY
    press(control, value: "\(p.x),\(p.y),\(mask),\(touch.tapCount),\(x),\(y)")
  }
}

@MainActor func postPressPoint(
  _ host: SessionView, _ target: ExactSceneTarget, _ shown: SessionView.CapturedPress?,
  _ value: String
) -> Bool {
  guard !value.isEmpty else { return false }
  guard let input = pressInput(target, shown) else { return true }
  if host.postNativeInput(input, .activate, value: value) {
    host.runPosted(shown: shown != nil, activation: true)
  }
  return true
}
