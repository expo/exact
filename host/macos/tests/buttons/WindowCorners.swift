#if compiler(>=6.4)
  @available(macOS 27, *)
  private final class ReferencePanel: NSView {
    override var cornerConfiguration: NSViewCornerConfiguration? {
      .corners(radius: .containerConcentric(4))
    }
  }
#endif

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    #if compiler(>=6.4)
      guard #available(macOS 27, *) else { return }
      guard let window, let host = sessionView else { fatalError("missing window") }
      func settle() {
        let deadline = Date(timeIntervalSinceNow: 10)
        while host.snapshot == nil || !macEditsSettled(host) {
          precondition(Date() < deadline, "the window did not settle")
          _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.01))
        }
      }
      settle()
      func view(_ name: String) -> NSView {
        let id = host.testIds.first(where: { $0.value == name })!.key
        return host.views[id]!
      }
      let panel = view("panel") as! SceneBoxView
      let reference = ReferencePanel()
      reference.isHidden = true
      host.addSubview(reference)
      for step in 0...3 {
        if step == 1 { window.setContentSize(NSSize(width: 536, height: 478)) }
        if step >= 2 { precondition(view("move").accessibilityPerformPress()) }
        window.layoutIfNeeded()
        settle()
        reference.frame = panel.convert(panel.bounds, to: host)
        reference.invalidateCornerConfiguration()
        let expected = reference.effectiveCornerRadii!.bottomLeft
        let glass = panel.paintSurface.subviews.first!
        let actual = CGFloat(panel.paint!.bottom_left_x)
        print("step", step, "panel", reference.frame, "AppKit", expected, "paint", actual)
        precondition(expected == actual && (expected == 4) == (step == 2))
        guard let effect = glass.subviews.first as? NSGlassEffectView else {
          fatalError("no glass")
        }
        if expected == 4 {
          precondition(glass.layer?.mask == nil && effect.cornerRadius == 4)
        } else {
          let path = (glass.layer?.mask as! CAShapeLayer).path!
          let h = glass.bounds.height
          precondition(!path.contains(CGPoint(x: expected * 0.25, y: h - expected * 0.25)))
          precondition(path.contains(CGPoint(x: expected * 0.35, y: h - expected * 0.35)))
        }
      }
    #endif
  }
}
