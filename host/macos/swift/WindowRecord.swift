import AppKit

// AppKit asks for the windows before it delivers a launch URL. Collect the
// requests until didFinishLaunching so only that URL can claim the primary.
@objc(ExactWindowRestoration)
@MainActor final class MacWindowRecord: NSObject, NSWindowRestoration {
  static let key = unsafeBitCast(MacWindowRecord.self, to: UnsafeRawPointer.self)
  static let primary = NSUserInterfaceItemIdentifier("exact.primary")
  static let field = "exact.window"
  var pending: Data?
  var saved: Data?
  var requests: [(NSUserInterfaceItemIdentifier, Data?, (NSWindow?, Error?) -> Void)] = []
  var ready = false

  static func state(_ object: NSObject) -> MacWindowRecord {
    if let record = objc_getAssociatedObject(object, key) as? MacWindowRecord { return record }
    let record = MacWindowRecord()
    objc_setAssociatedObject(object, key, record, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return record
  }

  static func restoreWindow(
    withIdentifier identifier: NSUserInterfaceItemIdentifier, state coder: NSCoder,
    completionHandler: @escaping (NSWindow?, Error?) -> Void
  ) {
    guard let app = NSApp.delegate as? ExactMacAppDelegate else {
      completionHandler(nil, nil)
      return
    }
    let bytes =
      coder.containsValue(forKey: field)
      ? coder.decodeObject(of: NSData.self, forKey: field) as Data? : nil
    let record = state(app)
    record.requests.append((identifier, bytes, completionHandler))
    if record.ready { finishMacRestoration(app) }
  }
}

@MainActor func waitsForMacRestoration(_ app: ExactMacAppDelegate) -> Bool { true }

@MainActor func finishMacRestoration(_ app: ExactMacAppDelegate) {
  let state = MacWindowRecord.state(app)
  state.ready = true
  let requests = state.requests
  state.requests.removeAll()
  guard !requests.isEmpty else { return }
  let primary = requests.first { $0.0 == MacWindowRecord.primary }
  if !app.started {
    app.startIfNeeded(presentation: primary == nil ? .auxiliariesOnly : .restore) { window, _ in
      MacWindowRecord.state(window).pending = primary?.1
    }
  }
  for (id, bytes, complete) in requests {
    if id == MacWindowRecord.primary {
      complete(app.sessionView?.window, nil)
    } else {
      complete(reopenMacWindow(app, id, bytes), nil)
    }
  }
}

@MainActor func enableMacRestoration(_ window: ExactWindow, primary: Bool) {
  if window.identifier == nil {
    window.identifier =
      primary ? MacWindowRecord.primary : .init("exact.blank." + UUID().uuidString)
  }
  window.restorationClass = MacWindowRecord.self
  window.isRestorable = true
}

extension ExactWindow {
  override func encodeRestorableState(with coder: NSCoder, backgroundQueue queue: OperationQueue) {
    super.encodeRestorableState(with: coder, backgroundQueue: queue)
    guard isRestorable, let view = sessionView, !view.retired, let raw = view.session else {
      return
    }
    let record = MacWindowRecord.state(self)
    if let saved = record.saved ?? record.pending {
      coder.encode(saved, forKey: MacWindowRecord.field)
    } else {
      let reply = MacWindowReply(raw)
      let field = MacWindowRecord.field
      queue.addOperation {
        reply.ready.wait()
        if let bytes = reply.bytes { coder.encode(bytes, forKey: field) }
      }
    }
  }
}

@MainActor func restoreMacValues(_ host: SessionView, _ raw: UnsafeMutableRawPointer) {
  guard let win = host.window as? ExactWindow, win.isRestorable else { return }
  let record = MacWindowRecord.state(win)
  guard let bytes = record.pending else { return }
  record.pending = nil
  let ok =
    !bytes.isEmpty
    && bytes.withUnsafeBytes {
      restoreMacRecord(raw, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
  if !ok { NSLog("Exact refused saved window. %@", host.sessionError()) }
}

@MainActor func invalidateMacValues(_ host: SessionView) {
  guard let win = host.window, win.isRestorable else { return }
  win.invalidateRestorableState()
}
