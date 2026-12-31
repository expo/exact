import UIKit

private final class PendingLink {
  static let key = unsafeBitCast(PendingLink.self, to: UnsafeRawPointer.self)
}

extension OriginStartup {
  fileprivate func receiveLink(_ url: String) {
    _ = takeOriginRecord(self)
    if let mounted {
      mounted.open(url)
    } else {
      objc_setAssociatedObject(self, PendingLink.key, url, .OBJC_ASSOCIATION_COPY_NONATOMIC)
    }
  }

  @objc func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
    if let url = contexts.first?.url { receiveLink(url.absoluteString) }
  }

  @objc func scene(_ scene: UIScene, continue activity: NSUserActivity) {
    if let url = destination(activity) { receiveLink(url) }
  }
}

private func destination(_ activity: NSUserActivity) -> String? {
  if activity.activityType == "exact.window.open" {
    return activity.userInfo?["exactUrl"] as? String
  }
  return activity.webpageURL?.absoluteString
}

@MainActor func connectOriginRoute(
  _ owner: OriginStartup, _ session: UISceneSession, _ options: UIScene.ConnectionOptions
) {
  let launch = (UIApplication.shared.delegate as? AppDelegate)?.takeLaunchURL()
  if let url = options.urlContexts.first?.url.absoluteString
    ?? options.userActivities.lazy.compactMap(destination).first ?? launch
  {
    owner.receiveLink(url)
  } else {
    keepOriginRecord(owner, session, options)
  }
}

@MainActor func takeOriginLink(_ owner: OriginStartup) -> String? {
  let key = PendingLink.key
  defer { objc_setAssociatedObject(owner, key, nil, .OBJC_ASSOCIATION_ASSIGN) }
  return objc_getAssociatedObject(owner, key) as? String
}
