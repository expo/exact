import AppKit

@MainActor final class MacWindowPage: NSObject {
  private weak var host: SessionView?
  private var seen = false
  var sent = (focused: false, hidden: false, kept: false, restores: UInt16(0))

  func stop() {
    NotificationCenter.default.removeObserver(self)
    host = nil
    seen = false
  }

  func observe(_ host: SessionView) {
    stop()
    guard !host.retired, let window = host.window else { return }
    self.host = host
    let center = NotificationCenter.default
    for name in [NSApplication.didHideNotification, NSApplication.didUnhideNotification] {
      center.addObserver(self, selector: #selector(changed), name: name, object: NSApp)
    }
    for name in [
      NSWindow.didMiniaturizeNotification, NSWindow.didDeminiaturizeNotification,
      NSWindow.didChangeOcclusionStateNotification,
    ] {
      center.addObserver(self, selector: #selector(changed), name: name, object: window)
    }
    publishWindowPage(host)
  }

  @objc private func changed(_ note: Notification) {
    if let host { publishWindowPage(host) }
  }

  func sample(_ host: SessionView) -> (focused: Bool, hidden: Bool, kept: Bool, restores: UInt16) {
    let primary = host.isPrimaryWindow ? (NSApp.delegate as? ExactMacAppDelegate)?.keptWindow : nil
    let kept = primary?.active == true
    var hidden = NSApp.isHidden || kept
    if let window = host.window {
      // A newly ordered window can report no visible pixels before its first presentation.
      let visible = window.occlusionState.contains(.visible)
      if visible { seen = true }
      hidden = hidden || window.isMiniaturized || (seen && window.isVisible && !visible)
    }
    return (host.isWindowKey && !hidden, hidden, kept, primary?.restores ?? 0)
  }
}
