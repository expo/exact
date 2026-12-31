private final class MacBackdropTint: NSView {
  private var name = ""

  func readBackdropColour(_ snapshot: Snapshot, _ node: UInt32) {
    name = backdropName(snapshot, node)
  }

  var resolvedBackdropColour: NSColor? { backdropColour(name) }

  override func viewDidMoveToWindow() {
    super.viewDidMoveToWindow()
    let center = NotificationCenter.default
    let change = NSColor.systemColorsDidChangeNotification
    center.removeObserver(self, name: change, object: nil)
    if window != nil {
      center.addObserver(self, selector: #selector(repaint), name: change, object: nil)
    }
  }

  @objc private func repaint() {
    (superview as? MacDialogBackdrop)?.refresh()
  }
}
