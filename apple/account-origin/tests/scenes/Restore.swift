import UIKit

// UIKit constructs these objects. Supply the getters the launch code reads.
@objcMembers final class Connection: NSObject {
  let stateRestorationActivity = NSUserActivity(activityType: "saved")
  let userActivities = Set<NSUserActivity>()
  @objc(URLContexts) var urls = Set<UIOpenURLContext>()
  var shortcutItem: UIApplicationShortcutItem?
}

final class Context: NSObject {
  @objc(URL) let url: URL
  init(_ address: String) { url = URL(string: address)! }
}

typealias Raw = UnsafeMutableRawPointer
func exact_session_free(_: Raw) {}
@_cdecl("exact_account_origin_login") func login(_: Raw) -> UInt32 { 1 }
func exact_account_view_waiting_for_login(_ raw: Raw) -> Bool { Int(bitPattern: raw) == 1 }
func exact_account_view_export_nav() {}
func exact_account_view_restore_nav() {}
func accountOriginRecord() -> String { "" }
func accountOriginAuthorize(_: SessionView, _: String, _: String, _: (Int32, String?) -> Void) {}

extension AccountOriginEntries {
  static func linked(
    record: String, support: String, appId: String, viewport: (Float, Float, Float),
    measure: @escaping ExactMeasure
  ) -> Self { fatalError("the test supplies the mounts") }
}

struct UIApplication {
  static let shared = UIApplication()
  var delegate: Any? { nil }
  enum State { case active }
  var applicationState: State { .active }
  static let protectedDataDidBecomeAvailableNotification = Notification.Name("unlock")
  static let didBecomeActiveNotification = Notification.Name("active")
}

@main struct Restore {
  @MainActor static func main() {
    for urls in [[], ["exact3:///"], ["callback:/done"], ["exact3:///a", "exact3:///b"]] {
      let owner = AccountOriginStartup()
      let connection = Connection()
      connection.urls = Set(urls.map { unsafeBitCast(Context($0), to: UIOpenURLContext.self) })
      owner.prepareLaunch(
        unsafeBitCast(connection, to: UISceneSession.self),
        unsafeBitCast(connection, to: UIScene.ConnectionOptions.self))
      let scene = unsafeBitCast(NSObject(), to: UIWindowScene.self)
      let saved = urls == ["exact3:///"] ? nil : connection.stateRestorationActivity
      guard owner.stateRestorationActivity(for: scene) === saved else {
        fputs("Unexpected activity at launch with \(urls)\n", stderr)
        exit(2)
      }
      owner.mount(Raw(bitPattern: 1))
      guard owner.mounted!.restored == nil, owner.stateRestorationActivity(for: scene) === saved
      else { exit(3) }
      owner.mount(nil)
      owner.mount(Raw(bitPattern: 2))
      guard owner.mounted!.restored === saved else { exit(4) }
      owner.mount(Raw(bitPattern: 3))
      guard owner.mounted!.restored == nil else { exit(5) }
    }
    print("Account scene restored")
  }
}
