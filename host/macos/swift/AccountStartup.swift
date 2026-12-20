import AppKit
import Security

@MainActor
enum MacAccountStartup {
  static func begin(in view: SessionView) {
    guard let window = view.window as? ExactWindow else { return }
    // An unentitled read can return item-not-found even when the subsequent add would fail.
    guard let id = Bundle.main.bundleIdentifier, let task = SecTaskCreateFromSelf(nil),
      let app = SecTaskCopyValueForEntitlement(task, "com.apple.application-identifier" as CFString, nil) as? String,
      app.hasSuffix("." + id), groups(task, match: app)
    else {
      let why = "Sign-in unavailable. Sign the app with a provisioning profile for its own Keychain access group."
      let label = NSTextField(wrappingLabelWithString: why)
      label.frame = view.bounds.insetBy(dx: 20, dy: 20)
      label.autoresizingMask = [.width, .height]
      view.originStartupStorage = label
      view.addSubview(label)
      view.presentRefusal(why)
      return
    }
    let size = view.bounds.size
    let support = NSHomeDirectory() + "/Library/Application Support/" + id
    let entries = AccountOriginEntries.linked(
      record: accountOriginRecord(), support: support, appId: id,
      viewport: (Float(size.width), Float(size.height), Float(NSFont.systemFontSize)),
      measure: measurePlainTextMac)
    let host = AccountOriginHost(
      entries: entries, planPath: { Bundle.main.path(forResource: "origin", ofType: "plan") ?? "" },
      isActive: { NSApp.isActive },
      protectedData: NSApplication.didBecomeActiveNotification,
      becameActive: NSApplication.didBecomeActiveNotification)
    view.originStartupStorage = host
    host.onMount = { [weak window, weak host] raw in
      guard let window, let old = window.sessionView, !old.retired,
        let app = NSApp.delegate as? ExactMacAppDelegate, let host
      else {
        if let raw { exact_session_free(raw) }
        return
      }
      // A retired view may still own a field editor, a draft and a pending sheet.
      old.teardownForTermination()
      let next = SessionView(planData: Data(), startURL: "/", frame: old.frame)
      next.originStartupStorage = host
      next.autoresizingMask = [.width, .height]
      next.appearance = old.appearance
      window.contentView = next
      window.sessionView = next
      window.initialFirstResponder = next
      app.sessionView = next
      next.isWindowKey = window.isKeyWindow
      if let raw { next.mountPreparedOriginSession(raw) }
    }
    host.onRefusal = { [weak window] in window?.sessionView?.presentRefusal($0) }
    host.onUpdate = { [weak window] in window?.sessionView?.take() }
    host.onAuthorize = { [weak window] url, callback, done in
      guard let current = window?.sessionView, !current.retired else { return done(1, nil) }
      accountOriginAuthorize(current, url, callback, done)
    }
    host.begin()
  }

  private static func groups(_ task: SecTask, match app: String) -> Bool {
    guard let value = SecTaskCopyValueForEntitlement(task, "keychain-access-groups" as CFString, nil)
    else { return true }
    return value as? [String] == [app]
  }
}
