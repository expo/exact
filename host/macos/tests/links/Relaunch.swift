import AppKit

// Return to the caller before the delegate replies, even on systems that run a modal loop.
final class ReviewApplication: NSApplication {
  var replies: [Bool] = []
  override func terminate(_ sender: Any?) {
    let review = (delegate as! ExactMacAppDelegate).applicationShouldTerminate(self)
    precondition(review == .terminateLater)
  }
  override func reply(toApplicationShouldTerminate approved: Bool) {
    replies.append(approved)
  }
}

@MainActor final class ExactMacAppDelegate: NSObject, NSApplicationDelegate {
  let store = DeliveryHost()
  var review: (@MainActor (Bool) -> Void)?
  var sessionView: SessionView?
  enum MacPresentation { case restore, auxiliariesOnly }
  var start: MacPresentation?
  var started: Bool { start != nil }

  func startIfNeeded(
    presentation: MacPresentation, prepare: (ExactWindow, SessionView) -> Void = { _, _ in }
  ) {
    start = presentation
  }

  func reviewMacQuit(_ completion: @escaping @MainActor (Bool) -> Void)
    -> NSApplication.TerminateReply
  {
    review = completion
    return .terminateLater
  }

  func finishQuit() -> NSApplication.TerminateReply { .terminateNow }
}

@MainActor final class DeliveryHost {
  static func attached(to app: ExactMacAppDelegate) -> DeliveryHost? { app.store }
  func readStaged(_ reply: @escaping @MainActor (Bool) -> Void) { reply(true) }
}

final class SessionView: NSView {
  let isPrimaryWindow = true
  let retired = false
  var session: UnsafeMutableRawPointer? { Unmanaged.passUnretained(self).toOpaque() }
  func presentRefusal(_ reason: String) { fatalError(reason) }
}

final class ExactWindow: NSWindow {
  static let headless = false
  var sessionView: SessionView?
  var restored: NSRect?
  var actions: [String] = []
  override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
    frameRect
  }
  func saveFrame(_ key: String) {}
  func restoreFrame(_ key: String) -> NSRect? {
    NSRect(x: 23, y: 34, width: 450, height: 300)
  }
}

final class MacWorkspace: NSObject {
  let host: SessionView? = SessionView()
}

func exportRelaunchRecord(_: UnsafeMutableRawPointer) -> Data? { nil }
func restoreRelaunchRecord(_: ExactWindow, _: Data?) {}
func macSidebarWindowName(_: SessionView) -> String { "" }
private func relaunchSettingsRoot(_: SessionView) -> String? { nil }
private func reopenAuxiliary(_: ExactMacAppDelegate, _: RelaunchWindow) { fatalError() }
@MainActor func showMacWindow(_ window: ExactWindow) { window.actions.append("activate") }
@MainActor func hideMacWindowIfKept(_ window: ExactWindow) -> Bool {
  window.actions.append("hide")
  return true
}

@MainActor private func checkRelaunch() throws {
  precondition(CommandLine.arguments.contains("--exact-background"))
  let application = ReviewApplication.shared as! ReviewApplication
  application.setActivationPolicy(.prohibited)
  var failed = false
  func check(_ ok: Bool, _ name: String) {
    print(name, ok ? "passed" : "failed")
    if !ok { failed = true }
  }

  let app = ExactMacAppDelegate()
  application.delegate = app
  let view = SessionView()
  requestMacRelaunch(view)
  app.review!(false)
  check(application.replies == [false], "cancel")
  application.terminate(nil)
  app.review!(true)
  check(application.replies == [false, true] && macRelaunchAfterQuit(app) == nil, "ordinary quit")
  requestMacRelaunch(view)
  app.review!(true)
  check(application.replies == [false, true, true] && macRelaunchAfterQuit(app) != nil, "approve")

  let file = tmpfile()!
  defer { fclose(file) }
  let handle = FileHandle(fileDescriptor: fileno(file), closeOnDealloc: false)
  try handle.write(contentsOf: PropertyListEncoder().encode([RelaunchWindow]()))
  try handle.seek(toOffset: 0)
  precondition(dup2(fileno(file), STDIN_FILENO) == STDIN_FILENO)
  check(reopenMacUpdate(app) && app.start == .auxiliariesOnly, "empty handoff")

  let frame = NSRect(x: -20000, y: -20000, width: 350, height: 250)
  let window = ExactWindow(
    contentRect: frame, styleMask: [.titled, .miniaturizable], backing: .buffered, defer: true)
  window.isReleasedWhenClosed = false
  window.alphaValue = 0
  window.animationBehavior = .none
  defer {
    window.orderOut(nil)
    window.close()
  }
  let workspace = MacWorkspace()
  for (minimized, hidden, actions) in [
    (false, true, ["hide"]), (false, false, ["activate"]), (true, false, []),
  ] {
    let data = try PropertyListSerialization.data(
      fromPropertyList: [
        "primary": true, "frame": [[frame.minX, frame.minY], [frame.width, frame.height]],
        "miniaturized": minimized, "hidden": hidden, "name": "",
      ], format: .binary, options: 0)
    let saved = try PropertyListDecoder().decode(RelaunchWindow.self, from: data)
    window.actions = []
    saved.prepare(window, view)
    if hidden {
      workspace.install(in: window)
      check(window.frame == frame, "workspace frame")
    }
    saved.show(window)
    check(window.actions == actions, "presentation \(actions)")
  }
  let deadline = Date(timeIntervalSinceNow: 10)
  while !window.isMiniaturized && Date() < deadline {
    _ = RunLoop.main.run(mode: .default, before: deadline)
  }
  check(window.isMiniaturized && !window.isVisible && !application.isActive, "minimized")
  if failed { exit(1) }
}

try MainActor.assumeIsolated { try checkRelaunch() }
