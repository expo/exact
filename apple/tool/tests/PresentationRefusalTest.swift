import AppKit
import ExactModules

final class App: NSApplication {
  var front = false
  override var isActive: Bool { front }
}

final class Window: NSWindow {
  var shown = false
  var attached: NSWindow?
  override var isVisible: Bool { shown }
  override var attachedSheet: NSWindow? { attached }
}

@main struct Main {
  @MainActor static func main() async throws {
    let app = App.shared as! App
    let window = Window(
      contentRect: .init(x: 0, y: 0, width: 100, height: 100), styleMask: [], backing: .buffered,
      defer: true)
    let host = ExactSDKHost(anchor: window.contentView!)
    let module = ExactModuleContext()
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .app, userActivation: true,
      foreground: true)
    host.begin(call) { true }
    host.bind(module, call, grants: [])
    func refused() async throws {
      do {
        let _: Bool = try await module.present(call) { _, _ in
          preconditionFailure("Presented over \(window)")
        }
        preconditionFailure("Accepted a presentation")
      } catch ModuleCallError.busy(resource: "presentation") {}
    }
    try await refused()
    window.shown = true
    try await refused()
    app.front = true
    window.attached = NSWindow()
    try await refused()
    window.attached = nil
    let shown: Bool = try await module.present(call) { presenter, reply in
      reply.send(presenter === window)
      return {}
    }
    precondition(shown, "Lost the window")
  }
}
