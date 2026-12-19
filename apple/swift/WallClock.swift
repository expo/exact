#if os(macOS)
  import AppKit

  typealias WallClockOwner = SessionView

  @MainActor
  func observeWallClock(_ view: SessionView) {
    let changed = #selector(SessionView.wallClockChanged(_:))
    for name in [Notification.Name.NSSystemClockDidChange, .NSSystemTimeZoneDidChange] {
      NotificationCenter.default.addObserver(view, selector: changed, name: name, object: nil)
    }
    NSWorkspace.shared.notificationCenter.addObserver(
      view, selector: changed, name: NSWorkspace.didWakeNotification, object: nil)
  }
#else
  import UIKit

  typealias WallClockOwner = ScreenController

  @MainActor
  func observeWallClock(_ screen: ScreenController) {
    for name in [UIApplication.significantTimeChangeNotification, .NSSystemTimeZoneDidChange] {
      NotificationCenter.default.addObserver(
        screen, selector: #selector(ScreenController.wallClockChanged(_:)), name: name, object: nil)
    }
  }
#endif

extension WallClockOwner {
  // A zone change can arrive on a background thread or during another host turn.
  @objc fileprivate nonisolated func wallClockChanged(_ notification: Notification) {
    DispatchQueue.main.async { [weak self] in
      if let self { refreshWallClock(self) }
    }
  }
}

@MainActor
func refreshWallClock(_ owner: WallClockOwner) {
  NSTimeZone.resetSystemTimeZone()
  tzset()
  #if os(macOS)
    guard !owner.retired, let session = owner.session else { return }
    guard refreshSessionWallClock(session) else {
      return owner.presentRefusal(owner.sessionError())
    }
    owner.take()
  #else
    for view in owner.sessions {
      guard let session = view.session else { continue }
      guard refreshSessionWallClock(session) else {
        view.refuse(view.sessionError())
        continue
      }
      view.take()
    }
  #endif
}
