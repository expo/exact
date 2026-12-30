import AppKit

// What the preview needs of the host. The sources of the preview, the lookup in `Controls.swift`
// and the viewport of an app that reads none follow this file.
class SessionView: NSView {
  var views: [UInt32: NSView] = [:]
  var refreshes = 0
  func presentRefusal(_ message: String) { fatalError(message) }
  func refreshAllAppearances() { refreshes += 1 }
}
struct Revision {}
struct Label { let font: NSFont }
final class SceneTextView: NSView { var label: Label? }
final class ExactWindow: NSWindow {}
@inline(__always) private func pageBesideSidebar<T>(_: T) -> SessionView? { nil }

@MainActor var layouts: [[Float]] = []
@MainActor func exact_session_resize(
  _: UnsafeMutableRawPointer, _ width: Float, _ height: Float, _ font: Float
) -> Bool {
  layouts.append([width, height, font])
  return true
}

@MainActor func checkPreview() {
  _ = NSApplication.shared
  let window = ExactWindow(
    contentRect: NSRect(x: 0, y: 0, width: 900, height: 640), styleMask: [.titled],
    backing: .buffered, defer: true)
  let page = SessionView(frame: window.contentView!.bounds)
  precondition(mountPreview(window, page))
  var viewport = AppViewport()
  let session = UnsafeMutableRawPointer(bitPattern: 8)!
  func edit(_ display: [String: Any]) {
    precondition(previewRequest(page, ["preview": display])?["applied"] as? Bool == true)
    precondition(viewport.resize(page, session) >= 0)
  }
  // A larger font lays the text out again in a page that keeps its size.
  viewport.start(page, session)
  edit(["width": 320, "height": 400, "text-scale": 3])
  edit(["width": 330, "height": 400, "text-scale": 3])
  edit(["width": 330, "height": 400])
  let system = Float(NSFont.systemFontSize)
  precondition(layouts == [[320, 400, 48], [330, 400, 48], [330, 400, system]], "\(layouts)")
  // An edit that leaves the settings alone draws nothing again.
  let refreshes = page.refreshes
  edit(["width": 330, "height": 400])
  precondition(page.refreshes == refreshes && layouts.count == 3)
  // A button in a sheet finds the session of the page behind it.
  let sheet = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: 200, height: 100), styleMask: [.titled],
    backing: .buffered, defer: true)
  let button = NSView(frame: .zero)
  sheet.contentView?.addSubview(button)
  window.addChildWindow(sheet, ordered: .above)
  precondition(button.enclosingSessionView(7) === page)
}

MainActor.assumeIsolated(checkPreview)
