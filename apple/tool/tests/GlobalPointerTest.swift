import AppKit

@MainActor class ExactModule { func destroy() {} }
struct CallContext { let requestId: UInt64 }
struct LocalGlobalPointer_StartListeningArgs {}
struct LocalGlobalPointer_StopListeningArgs {}
struct GlobalPointerEvent: Sendable {
  let kind: String
  let screenX, screenY, button: Double
  let shiftKey, ctrlKey, altKey, metaKey: Bool
  let time: Double
}
enum ModuleCallError: Error {
  case declaredRefusal(reason: String)
  case custom(code: String, message: String)
}

// Intercept only registration. AppKit decodes real Quartz events without posting to the desktop.
@MainActor private final class Monitor {
  var handler: ((NSEvent) -> Void)?
  func addGlobalMonitorForEvents(
    matching mask: NSEvent.EventTypeMask, handler: @escaping (NSEvent) -> Void
  ) -> Any? {
    precondition(self.handler == nil)
    precondition(
      mask == [
        .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp, .otherMouseDown,
        .otherMouseUp,
      ])
    self.handler = handler
    return self
  }
  func removeMonitor(_ token: Any) {
    precondition(token as? Monitor === self && handler != nil)
    handler = nil
  }
}

private let probe = TaskLocal<Monitor?>(wrappedValue: nil)

@main struct Test {
  @MainActor static func main() async throws {
    alarm(10)
    let monitor = Monitor()
    try await probe.withValue(monitor) {
      let module = GlobalPointerModule()
      let call = CallContext(requestId: 1)
      func start() async throws {
        let ready = try await module.startListening(context: call, args: .init())
        precondition(ready)
      }
      try await start()
      precondition(monitor.handler == nil)
      // Withdraw the last read and reopen it before the cleanup task can run.
      do {
        let first = module.presses(context: .init(requestId: 3))
        withExtendedLifetime(first) { precondition(monitor.handler != nil) }
      }
      let sole = module.presses(context: call)
      precondition(monitor.handler == nil)
      try await start()
      let clicks = Clicks(origin: CGPoint(x: -20, y: 37))
      withExtendedLifetime(sole) {
        for i in 0..<65 { monitor.handler!(NSEvent(cgEvent: clicks.event(i))!) }
        // The last reader has failed, even if nobody drains its queue.
        guard monitor.handler == nil else { exit(43) }
      }
      let stream = module.presses(context: .init(requestId: 4))
      precondition(monitor.handler == nil)
      try await start()
      try await start()
      let stale = monitor.handler!
      _ = try await module.stopListening(context: call, args: .init())
      precondition(monitor.handler == nil)
      try await start()
      let epoch = Date().timeIntervalSince1970 - ProcessInfo.processInfo.systemUptime
      let base = ProcessInfo.processInfo.systemUptime - 2
      let slow = module.presses(context: .init(requestId: 2))
      for i in 0..<65 {
        let event = clicks.event(i)
        event.timestamp = UInt64((base + Double(i) / 100) * 1e9)
        let input = NSEvent(cgEvent: event)!
        stale(input)
        monitor.handler!(input)
        if i == 35 {
          var it = stream.makeAsyncIterator()
          for j in 0..<36 {
            let e = try await it.next()!
            clicks.check(e, j)
            precondition(abs(e.time - (epoch + base) * 1000 - Double(j * 10)) < 5)
          }
        }
      }
      var count = 0
      do {
        for try await edge in slow {
          precondition(edge.screenX == Double(count / 2 - 20))
          count += 1
        }
        fatalError("missing overflow")
      } catch ModuleCallError.custom(code: "OverflowError", message: _) {
        precondition(count == 64 && monitor.handler != nil)
      }
      module.destroy()
      guard monitor.handler == nil else { exit(42) }
      for try await _ in stream { count += 1 }
      precondition(count == 64 + 29)
    }
  }
}
