// The completion owns one retain until the worker answers or discards the request.
private final class MacWindowReply: @unchecked Sendable {
  let ready: DispatchGroup
  private(set) var bytes: Data?

  init(_ raw: UnsafeMutableRawPointer, group: DispatchGroup = DispatchGroup()) {
    ready = group
    ready.enter()
    exact_worker_export_window(raw, Unmanaged.passRetained(self).toOpaque()) {
      context, ptr, count in
      let reply = Unmanaged<MacWindowReply>.fromOpaque(context!).takeRetainedValue()
      if let ptr {
        reply.bytes = Data(bytes: ptr, count: count)
      }
      reply.ready.leave()
    }
  }
}

@MainActor func saveMacWindows(_ app: ExactMacAppDelegate) -> Bool {
  let group = DispatchGroup()
  let pending = NSApp.windows.compactMap { window -> (ExactWindow, MacWindowReply)? in
    guard let win = window as? ExactWindow, win.isRestorable, let view = win.sessionView,
      !view.retired, let raw = view.session
    else { return nil }
    return (win, MacWindowReply(raw, group: group))
  }
  guard !pending.isEmpty else { return false }
  let finish: @MainActor () -> Void = {
    for (window, reply) in pending {
      // An empty answer also completes the export. AppKit must not ask again during teardown.
      MacWindowRecord.state(window).saved = reply.bytes ?? Data()
      window.invalidateRestorableState()
    }
    let result = app.completeQuit()
    if result == .terminateCancel {
      for (window, _) in pending {
        MacWindowRecord.state(window).saved = nil
        window.invalidateRestorableState()
      }
    }
    app.replyToQuit(result)
  }
  // AppKit can run only the modal loop while it waits for a termination reply.
  group.notify(queue: .global()) {
    RunLoop.main.perform(inModes: [.common, .modalPanel]) {
      MainActor.assumeIsolated {
        finish()
      }
    }
    CFRunLoopWakeUp(CFRunLoopGetMain())
  }
  return true
}
