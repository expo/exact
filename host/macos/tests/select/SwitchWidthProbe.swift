import AppKit

typealias MacSwitch = NSSwitch

/// The parts of `MacFormView` that place a control and give its view to another row.
class MacFormView: NSView {
  private(set) var nodeId: UInt32
  let control: NSControl

  init(nodeId: UInt32, frame: NSRect, control: NSControl, action _: Selector) {
    (self.nodeId, self.control) = (nodeId, control)
    super.init(frame: frame)
    addSubview(control)
  }
  @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

  override func layout() {
    super.layout()
    control.frame = controlFrame
  }
  var controlFrame: NSRect { bounds }
  func resetForRecycle(newId: UInt32) { nodeId = newId }
  func send(_: String) {}
}

@main struct SwitchWidthProbe {
  @MainActor static func main() {
    _ = NSApplication.shared
    let view = SceneSwitchView(nodeId: 1)
    let native = view.toggle.intrinsicContentSize.width
    let narrow = native - 3
    func place(_ width: CGFloat) {
      view.setFrameSize(NSSize(width: width, height: 31))
      view.layoutSubtreeIfNeeded()
    }
    for width in [0, native, native + 10, native - 0.4, narrow, 0, narrow] { place(width) }
    precondition(view.toggle.frame.width == native && view.toggle.frame.midX == narrow / 2)
    // The next row has a box of the same size.
    view.resetForRecycle(newId: 2)
    place(narrow)
    print("switch has \(narrow) pt but needs \(native) pt")
    print("state \(MemoryLayout<SwitchWidthWarning>.size)")
  }
}
