import AppKit

@MainActor func waitsForSpotlight(_ app: ExactMacAppDelegate) -> Bool { true }

extension ExactMacAppDelegate {
  @MainActor func application(
    _ application: NSApplication, continue activity: NSUserActivity,
    restorationHandler: @escaping ([NSUserActivityRestoring]) -> Void
  ) -> Bool {
    guard let route = spotlightLocation(activity) else { return false }
    open(route: route)
    return true
  }

  @MainActor func open(route: String) {
    if !started { startIfNeeded(at: route) } else { openMacProtocol(self, route) }
  }
}
