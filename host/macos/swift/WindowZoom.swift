import AppKit

@MainActor func addMacWindowZoom(to menu: NSMenu) {
  // The shared development host can run a bundle without an ideal size.
  let options = ExactWindow.options
  let named = options["named"] as? [String: [String: Double]]
  guard
    options["idealWidth"] != nil
      || named?.values.contains(where: { $0["idealWidth"] != nil }) == true
  else { return }
  menu.addItem(
    withTitle: macMenuTitle("Zoom"), action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
}

extension ExactWindow {
  // AppKit asks the window itself when its delegate has no standard frame.
  // It keeps the user's frame for the next Zoom.
  @objc func windowWillUseStandardFrame(_ window: NSWindow, defaultFrame visible: NSRect) -> NSRect
  {
    let options = Self.options
    let name = sessionView.map(macSidebarWindowName) ?? ""
    let named = options["named"] as? [String: [String: Double]]
    guard let width = named?[name]?["idealWidth"] ?? options["idealWidth"] as? Double,
      let height = named?[name]?["idealHeight"] ?? options["idealHeight"] as? Double
    else { return visible }
    let content = NSRect(x: 0, y: 0, width: width, height: height)
    let size = frameRect(forContentRect: content).size.atLeast(minSize)
    let w = min(visible.width, size.width)
    let h = min(visible.height, size.height)
    let x = max(visible.minX, min(frame.minX, visible.maxX - w))
    let y = max(visible.minY, min(frame.maxY, visible.maxY) - h)
    return NSRect(x: x, y: y, width: w, height: h)
  }
}
