import UIKit

@inline(__always) func supportsWindowRestoration(_: ScreenController) -> Bool { true }

/// The `start_url` of app.json, unless it is the root (LLP 1212.003 D2).
func freshWindowLocation(_: ScreenController) -> String {
  Bundle.main.object(forInfoDictionaryKey: "ExactStartLocation") as? String ?? "exact3:///"
}

@MainActor enum SceneRecord {
  static func export(_ view: SessionView, target: String? = nil) -> NSUserActivity? {
    guard let session = view.session else { return nil }
    var len = 0
    guard let ptr = exact_session_export_nav(session, &len), len > 0 else { return nil }
    let activity = NSUserActivity(activityType: "exact.window.restore")
    let rooted = (view.window?.rootViewController as? ScreenController)?.rootedLaunch == true
    activity.isEligibleForHandoff = false
    activity.userInfo = ["nav": Data(bytes: ptr, count: len), "rooted": rooted]
    activity.requiredUserInfoKeys = ["nav", "rooted"]
    if let target { activity.targetContentIdentifier = target }
    return activity
  }

  static func restore(_ view: SessionView, _ activity: NSUserActivity) -> Bool {
    guard let session = view.session,
      let data = activity.userInfo?["nav"] as? Data, !data.isEmpty
    else { return false }
    let ok = data.withUnsafeBytes {
      exact_session_restore_nav(session, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
    if ok { view.take() } else { NSLog("Exact refused saved navigation. %@", view.sessionError()) }
    return ok
  }
}
