import UIKit

// A scene may go into the background while the collection is still opening.
extension OriginStartup {
  fileprivate static let recordKey = unsafeBitCast(OriginStartup.self, to: UnsafeRawPointer.self)

  fileprivate var waitingRecord: NSUserActivity? {
    get { objc_getAssociatedObject(self, Self.recordKey) as? NSUserActivity }
    set {
      objc_setAssociatedObject(self, Self.recordKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  @objc func stateRestorationActivity(for scene: UIScene) -> NSUserActivity? {
    waitingRecord ?? mounted?.exportWindowRestorationActivity()
  }
}

@MainActor func connectOriginRecord(
  _ owner: OriginStartup, _ session: UISceneSession, _ options: UIScene.ConnectionOptions
) {
  let launch = (UIApplication.shared.delegate as? AppDelegate)?.takeLaunchURL()
  guard launch == nil, options.shortcutItem == nil, options.urlContexts.isEmpty,
    !options.userActivities.contains(where: {
      $0.webpageURL != nil || ($0.userInfo?["exactUrl"] as? String)?.isEmpty == false
    })
  else { return }
  owner.waitingRecord = session.stateRestorationActivity
}

@MainActor func restoreOriginRecord(_ owner: OriginStartup, _ host: SessionView) {
  guard let record = owner.waitingRecord else { return }
  owner.waitingRecord = nil
  _ = host.restoreWindowActivity(record)
}
