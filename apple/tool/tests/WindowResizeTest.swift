import AppKit

struct CallContext {}
struct WindowResize: Equatable {
  let active: Bool
  let completed: Int64
}
enum ModuleCallError: Error {
  case declaredRefusal(reason: String)
}

@MainActor class ExactModule {
  let context = Context()
  func destroy() {}
}

final class Geometry: NSObject {
  let isInteractivelyResizing: Bool
  init(_ active: Bool) { isInteractivelyResizing = active }
}

@MainActor final class Context: NSObject {
  private let own = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: 480, height: 320), styleMask: [.resizable, .titled],
    backing: .buffered, defer: true)
  @objc dynamic var effectiveGeometry = Geometry(false)

  func window(_: CallContext) throws -> NSWindow { own }
  func windowScene(_: CallContext) throws -> Context { self }

  func drag(_ active: Bool) {
    let name =
      active ? NSWindow.willStartLiveResizeNotification : NSWindow.didEndLiveResizeNotification
    NotificationCenter.default.post(name: name, object: own)
    effectiveGeometry = Geometry(active)
  }

  func resize() {
    own.setContentSize(NSSize(width: 420, height: 320))
    effectiveGeometry = Geometry(effectiveGeometry.isInteractivelyResizing)
  }
}

@main struct Main {
  @MainActor static func main() async throws {
    _ = NSApplication.shared
    let first = WindowResizeModule()
    let other = WindowResizeModule()
    let a = first.windowResize(context: CallContext())
    let b = other.windowResize(context: CallContext())
    other.context.resize()
    first.context.drag(true)
    first.context.resize()
    let joined = first.windowResize(context: CallContext())
    first.context.drag(true)
    first.context.drag(false)
    first.context.drag(false)
    first.context.drag(true)
    first.context.drag(false)
    first.destroy()
    other.destroy()
    let idle = WindowResize(active: false, completed: 0)
    let edges = [
      WindowResize(active: true, completed: 0), WindowResize(active: false, completed: 1),
      WindowResize(active: true, completed: 1), WindowResize(active: false, completed: 2),
    ]
    for (stream, expected) in [(a, [idle] + edges), (b, [idle]), (joined, edges)] {
      var actual = [WindowResize]()
      for try await value in stream { actual.append(value) }
      precondition(actual == expected, "Expected \(expected), got \(actual)")
    }
  }
}
