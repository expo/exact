import AppKit
import ExactAppModules
import ExactModules
import LocalGlobalPointer

@main @MainActor struct Test {
  static func main() {
    alarm(30)
    if CommandLine.arguments.contains("--target") { target() }
    let live = CommandLine.arguments.contains("--window")
    Task {
      do {
        try await check(live)
        exit(0)
      } catch {
        print(error)
        exit(1)
      }
    }
    if live {
      let app = NSApplication.shared
      app.setActivationPolicy(.accessory)
      app.run()
    } else {
      dispatchMain()
    }
  }

  static func check(_ live: Bool) async throws {
    let module = LocalGlobalPointerProvider().init(context: ExactModuleContext())
    func call(_ name: String, pressed: Bool = false) async throws {
      let context = CallContext(
        sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: pressed ? .userGesture : .app,
        userActivation: pressed, foreground: true)
      let result = try await LocalGlobalPointerInvoke(module, name, context, Data("{}".utf8))
      precondition(result == Data("true".utf8))
    }
    do {
      try await call("startListening")
      fatalError("started without a press")
    } catch let refusal as ModuleCallError {
      precondition(refusal == .presentationRefused)
    }
    try await call("startListening", pressed: true)
    if live {
      try await record(module) { try await call("stopListening") }
    } else {
      try await call("stopListening")
      module.destroy()
    }
  }

  // Only the target process shows a window. Count delivery there independently.
  static func target() -> Never {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let window = NSWindow(
      contentRect: NSScreen.screens[0].visibleFrame, styleMask: .titled,
      backing: .buffered, defer: false)
    let pipe = FileHandle.standardOutput
    var count = 0
    _ = NSEvent.addLocalMonitorForEvents(matching: [
      .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp, .otherMouseDown, .otherMouseUp,
    ]) { event in
      count += 1
      if count == 38 { pipe.write(Data([1])) }
      return event
    }
    _ = NotificationCenter.default.addObserver(
      forName: NSWindow.didBecomeKeyNotification, object: window, queue: .main
    ) { _ in pipe.write(Data([0])) }
    window.makeKeyAndOrderFront(nil)
    app.activate()
    app.run()
    exit(1)
  }

  static func record(_ module: ExactModule, stop: () async throws -> Void) async throws {
    let hidden = NSWindow()
    hidden.orderOut(nil)
    let receiver = Process()
    receiver.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
    receiver.arguments = ["--target"]
    let pipe = Pipe()
    receiver.standardOutput = pipe
    try receiver.run()
    defer { receiver.terminate() }
    let input = pipe.fileHandleForReading
    precondition(input.readData(ofLength: 1) == Data([0]))
    let clicks = Clicks(origin: CGPoint(x: 200, y: 200))
    var edges = [GlobalPointerEvent]()
    let began = Date().timeIntervalSince1970 * 1000
    let context = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 2, origin: .app,
      userActivation: false, foreground: true)
    func post(_ event: CGEvent) {
      precondition(
        NSWorkspace.shared.frontmostApplication?.processIdentifier == receiver.processIdentifier)
      event.post(tap: .cgSessionEventTap)
    }
    let (finish, signal) = AsyncStream<Void>.makeStream()
    var next = finish.makeAsyncIterator()
    let reader = Task {
      // Post once the generated adapter has opened the stream and suspended for input.
      DispatchQueue.main.async {
        post(
          CGEvent(
            mouseEventSource: nil, mouseType: .mouseMoved,
            mouseCursorPosition: CGPoint(x: 200, y: 200), mouseButton: .left)!)
        post(
          CGEvent(
            scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: 1, wheel2: 0,
            wheel3: 0)!)
        for down in [true, false] {
          post(CGEvent(keyboardEventSource: nil, virtualKey: 49, keyDown: down)!)
        }
        for i in 0..<36 { post(clicks.event(i)) }
      }
      return try await LocalGlobalPointerInvoke(module, "presses", context, Data("{}".utf8)) {
        data in
        let e = try! JSONDecoder().decode(GlobalPointerEvent.self, from: data)
        precondition(!hidden.isVisible)
        edges.append(e)
        if e.screenX == 217 && e.kind == "up" { signal.yield(()) }
        return true
      }
    }
    _ = await next.next()
    print("Received \(edges.count) of 36 edges")
    fflush(stdout)
    precondition(edges.count == 36)
    let ended = Date().timeIntervalSince1970 * 1000
    for (i, event) in edges.enumerated() {
      clicks.check(event, i)
      precondition(event.time >= began - 1 && event.time <= ended + 1)
    }
    try await stop()
    let barrier = NSEvent.addGlobalMonitorForEvents(matching: .leftMouseUp) { _ in
      signal.yield(())
    }!
    post(clicks.event(0))
    post(clicks.event(1))
    _ = await next.next()
    NSEvent.removeMonitor(barrier)
    module.destroy()
    _ = try await reader.value
    precondition(input.readData(ofLength: 1) == Data([1]) && edges.count == 36)
  }
}
