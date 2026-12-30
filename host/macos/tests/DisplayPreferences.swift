private let readsDisplay: UInt32 = 1 | 1 << 2 | 1 << 19 | 1 << 20

// These stand in for the settings of the Mac that runs the test.
final class NSWorkspace: NSObject {
  static let shared = NSWorkspace()
  static let accessibilityDisplayOptionsDidChangeNotification = Notification.Name("options")
  let notificationCenter = NotificationCenter()
  @objc dynamic var isVoiceOverEnabled = false
  var accessibilityDisplayShouldReduceMotion = false
  var accessibilityDisplayShouldReduceTransparency = false
  var accessibilityDisplayShouldIncreaseContrast = false
  var accessibilityDisplayShouldDifferentiateWithoutColor = false
  var borders = false
  var bordersChanged: (@MainActor () -> Void)?
}
func macShowsBorders() -> Bool { NSWorkspace.shared.borders }
func observeMacBorders(_ changed: @escaping @MainActor () -> Void) -> NSObject? {
  NSWorkspace.shared.bordersChanged = changed
  return NSObject()
}

@MainActor private var reports: [UInt32] = []

@MainActor func reportWindowInsets(
  _ raw: UnsafeMutableRawPointer, _ width: Float, _ height: Float, _ font: Float,
  _ insets: ExactSafeAreaInsets, _ hasContent: Bool, _ content: ExactSafeAreaInsets,
  _ hasScreen: Bool, _ screen: ExactSafeAreaInsets, _ frames: UnsafePointer<ExactWindowFrames>?,
  _ hasScheme: Bool, _ dark: Bool, _ hasReader: Bool, _ reader: Bool,
  _ fullscreen: Bool, _ display: UInt32
) -> Int32 {
  precondition(!hasScheme && !hasReader, "this app asks for neither")
  reports.append(display)
  return exact_session_resize_with_insets(raw, width, height, font, insets)
}

MainActor.assumeIsolated {
  _ = NSApplication.shared
  let system = NSWorkspace.shared
  let frame = NSMakeRect(0, 0, 400, 300)
  let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: true)
  let host = SessionView(frame: frame)
  window.contentView = host
  let (motion, contrast, color, borders): (UInt32, UInt32, UInt32, UInt32) =
    (1, 1 << 2, 1 << 19, 1 << 20)
  @MainActor func change(_ expected: [UInt32], _ edit: () -> Void) {
    reports.removeAll()
    edit()
    system.notificationCenter.post(
      name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
    host.layoutSubtreeIfNeeded()
    precondition(reports == expected, "\(reports), expected \(expected)")
    precondition(host.bounds.size == frame.size)
  }
  @MainActor func acceptRetry(_ expected: UInt32) {
    host.result = 1
    reports.removeAll()
    let deadline = Date().addingTimeInterval(5)
    while !host.needsLayout && reports.isEmpty {
      precondition(Date() < deadline, "missing retry after queue full")
      RunLoop.main.run(mode: .default, before: deadline)
    }
    host.layoutSubtreeIfNeeded()
    precondition(reports == [expected], "\(reports), expected \(expected)")
  }

  // The first report, before the app opens, has the settings.
  system.accessibilityDisplayShouldReduceMotion = true
  host.result = -2
  host.ready = true
  host.needsLayout = true
  host.layoutSubtreeIfNeeded()
  precondition(reports == [motion] && host.openings == 0)
  acceptRetry(motion)
  precondition(host.openings == 1)

  change([0]) { system.accessibilityDisplayShouldReduceMotion = false }
  change([motion]) { system.accessibilityDisplayShouldReduceMotion = true }
  change([motion | color]) { system.accessibilityDisplayShouldDifferentiateWithoutColor = true }
  change([motion]) { system.accessibilityDisplayShouldDifferentiateWithoutColor = false }
  change([motion | contrast]) { system.accessibilityDisplayShouldIncreaseContrast = true }
  // The app does not read this one.
  change([]) { system.accessibilityDisplayShouldReduceTransparency = true }

  // A full queue keeps the change for the next layout.
  host.result = -2
  change([contrast]) { system.accessibilityDisplayShouldReduceMotion = false }
  acceptRetry(contrast)

  reports.removeAll()
  system.borders = true
  system.bordersChanged!()
  host.layoutSubtreeIfNeeded()
  precondition(reports == [contrast | borders] && host.bounds.size == frame.size)

  host.viewport.stop()
  host.needsLayout = false
  system.accessibilityDisplayShouldIncreaseContrast = false
  system.notificationCenter.post(
    name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
  system.bordersChanged!()
  precondition(!host.needsLayout, "a closed session follows nothing")
}
