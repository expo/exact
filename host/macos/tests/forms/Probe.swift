import AppKit
import ExactAppModules

final class ObservedBar: ImportIndicator {
  var running = false
  override func startAnimation(_ sender: Any?) {
    super.startAnimation(sender)
    running = true
  }
  override func stopAnimation(_ sender: Any?) {
    super.stopAnimation(sender)
    running = false
  }
}

@main
struct Probe {
  @MainActor static func main() throws {
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 480, height: 64),
      styleMask: [.titled], backing: .buffered, defer: false)
    let indicator = ObservedBar()
    let events = ExactNativeEvents(
      emit: { _, _ in preconditionFailure() }, onIntrinsicSize: { _ in })
    let bar = ImportBar(events: events, indicator: indicator)
    let status = NSTextField(labelWithString: "Status")
    let cancel = NSButton(title: "Cancel", target: nil, action: nil)
    let row = NSStackView(views: [status, bar.view, cancel])
    indicator.setContentHuggingPriority(.defaultLow, for: .horizontal)
    indicator.heightAnchor.constraint(equalToConstant: 32).isActive = true
    window.contentView = row
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    var positions: [NSRect]?
    for value: Double? in [nil, 0.4, 0.8, nil] {
      try bar.setProps([
        "label": "Import", "known": String(value != nil), "fraction": String(value ?? 0.8),
      ])
      row.layoutSubtreeIfNeeded()
      let frames = [status.frame, cancel.frame]
      precondition(status.frame.width > 0 && cancel.frame.minX > status.frame.maxX)
      if let positions { precondition(positions == frames) }
      positions = frames
      precondition(bar.view === indicator && indicator.style == .bar)
      precondition(
        indicator.running == (value == nil) && indicator.isIndeterminate == (value == nil))
      precondition(indicator.accessibilityLabel() == "Import")
      if let value {
        precondition(indicator.accessibilityValue() as? Double == value)
      } else {
        precondition(indicator.accessibilityValue() == nil)
      }
    }
    bar.destroy()
    precondition(!indicator.running)
  }
}
