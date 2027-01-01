import AppKit

// The next process gets only the windows of this quit. Normal launches and
// recovery after a failed start never replay this handoff.
private struct RelaunchWindow: Codable {
  let primary: Bool
  let frame: NSRect
  let miniaturized: Bool
  let hidden: Bool
  let name: String
  let settingsRoot: String?
  let record: Data?

  @MainActor init?(_ window: NSWindow) {
    guard let window = window as? ExactWindow, let host = window.sessionView,
      !host.retired, let raw = host.session
    else { return nil }
    primary = host.isPrimaryWindow
    frame = window.frame
    miniaturized = window.isMiniaturized
    hidden = !window.isVisible && !miniaturized
    name = macSidebarWindowName(host)
    // Reusing Settings compares its original request with the new one, even on a subpage.
    settingsRoot = relaunchSettingsRoot(host)
    // Signed builds use a direct session, so the snapshot is ready before teardown.
    record = MacWindowReply(raw).bytes
  }

  @MainActor func prepare(_ window: ExactWindow, _ host: SessionView) {
    window.restored = frame
    window.setFrame(frame, display: false)
    MacWindowRecord.state(window).pending = record
  }

  @MainActor func show(_ window: ExactWindow?) {
    guard let window, !ExactWindow.headless else { return }
    if hidden, hideMacWindowIfKept(window) { return }
    if miniaturized {
      window.miniaturize(nil)
    } else {
      showMacWindow(window)
    }
  }
}

private enum MacRelaunch {
  static let key = unsafeBitCast(MacRelaunch.self, to: UnsafeRawPointer.self)
  static let flag = "-ExactRelaunch"
}

var macRestoringUpdate: Bool { CommandLine.arguments.dropFirst().first == MacRelaunch.flag }

@MainActor func requestMacRelaunch(_ view: SessionView) {
  guard let app = NSApp.delegate as? ExactMacAppDelegate,
    objc_getAssociatedObject(app, MacRelaunch.key) == nil
  else { return }
  guard let host = DeliveryHost.attached(to: app) else {
    view.presentRefusal("relaunch() needs a working signed update store.")
    return
  }
  // Coalesce presses while checking. An unrelated quit must still exit normally.
  objc_setAssociatedObject(app, MacRelaunch.key, true, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  host.readStaged { [weak view] staged in
    defer {
      objc_setAssociatedObject(app, MacRelaunch.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    guard staged, let view, !view.retired, DeliveryHost.attached(to: app) === host
    else { return }
    // terminate returns if the app cancels, including after a deferred reply.
    objc_setAssociatedObject(app, MacRelaunch.key, host, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    NSApp.terminate(nil)
  }
}

@MainActor func macRelaunchAfterQuit(_ app: ExactMacAppDelegate) -> (() -> Void)? {
  guard objc_getAssociatedObject(app, MacRelaunch.key) is DeliveryHost,
    let executable = Bundle.main.executableURL
  else { return nil }
  let windows = NSApp.windows.compactMap { RelaunchWindow($0) }
  return {
    do {
      // Use an anonymous file so a large set of windows cannot block on pipe capacity.
      let bytes = try PropertyListEncoder().encode(windows)
      guard let file = tmpfile() else { throw CocoaError(.fileWriteUnknown) }
      defer { fclose(file) }
      let input = FileHandle(fileDescriptor: fileno(file), closeOnDealloc: false)
      try input.write(contentsOf: bytes)
      try input.seek(toOffset: 0)
      let next = Process()
      next.executableURL = executable
      next.arguments = [MacRelaunch.flag] + (ExactWindow.headless ? ["--exact-background"] : [])
      next.standardInput = input
      try next.run()
    } catch {
      NSLog("Exact could not relaunch. Open the app again. %@", error.localizedDescription)
    }
  }
}

@MainActor func reopenMacUpdate(_ app: ExactMacAppDelegate) -> Bool {
  var info = stat()
  guard macRestoringUpdate, fstat(STDIN_FILENO, &info) == 0,
    info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 0, info.st_uid == geteuid()
  else { return false }
  do {
    let input = FileHandle.standardInput
    let data = try input.readToEnd() ?? Data()
    let windows = try PropertyListDecoder().decode([RelaunchWindow].self, from: data)
    if let main = windows.first(where: { $0.primary }) {
      app.startIfNeeded(presentation: .restore, prepare: main.prepare)
      main.show(app.sessionView?.window as? ExactWindow)
    } else if !windows.isEmpty {
      app.startIfNeeded(presentation: .auxiliariesOnly)
    }
    for other in windows where !other.primary { reopenAuxiliary(app, other) }
    return app.started
  } catch {
    NSLog("Exact could not restore the windows. %@", error.localizedDescription)
    return false
  }
}
