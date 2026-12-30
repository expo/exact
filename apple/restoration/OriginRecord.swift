import UIKit

// A scene may go into the background while the collection is still opening.
extension CollectionRecordOwner {
  fileprivate static let recordKey = unsafeBitCast(
    CollectionRecordOwner.self, to: UnsafeRawPointer.self)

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
  _ owner: CollectionRecordOwner, _ session: UISceneSession, _ options: UIScene.ConnectionOptions
) {
  let launch = (UIApplication.shared.delegate as? AppDelegate)?.takeLaunchURL()
  guard launch == nil, options.urlContexts.isEmpty,
    !options.userActivities.contains(where: { $0.webpageURL != nil })
  else { return }
  keepOriginRecord(owner, session, options)
}

// The account scene already checked which incoming URLs it can open.
@MainActor func keepOriginRecord(
  _ owner: CollectionRecordOwner, _ session: UISceneSession, _ options: UIScene.ConnectionOptions
) {
  guard options.shortcutItem == nil,
    !options.userActivities.contains(where: {
      ($0.userInfo?["exactUrl"] as? String)?.isEmpty == false
    })
  else { return }
  owner.waitingRecord = session.stateRestorationActivity
}

@MainActor func takeOriginRecord(_ owner: CollectionRecordOwner) -> NSUserActivity? {
  defer { owner.waitingRecord = nil }
  return owner.waitingRecord
}
