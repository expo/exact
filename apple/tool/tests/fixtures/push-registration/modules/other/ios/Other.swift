import ExactAppModules
import UIKit

final class OtherModule: ExactModule {
  private var count = 0

  func pushRegistration(_ result: Result<Data, Error>) { count += 1 }

  override class var views: [String: ExactNativeFactory] {
    [
      Other.tag: Other.factory { module, events in
        DispatchQueue.main.async { module.inject() }
        return Other(events: events)
      }
    ]
  }

  private func inject() {
    let app = UIApplication.shared
    let delegate = app.delegate!
    let center = NotificationCenter.default
    let observer = center.addObserver(
      forName: .init("ExactPushRegistration"), object: nil, queue: nil
    ) {
      [weak self] _ in MainActor.assumeIsolated { self?.count += 1 }
    }
    defer { center.removeObserver(observer) }
    delegate.application?(app, didRegisterForRemoteNotificationsWithDeviceToken: Data([1]))
    delegate.application?(
      app, didFailToRegisterForRemoteNotificationsWithError: URLError(.timedOut))
    delegate.application?(app, didRegisterForRemoteNotificationsWithDeviceToken: Data([2]))
    try! JSONEncoder().encode(count).write(
      to: URL.documentsDirectory.appending(path: "other.json"), options: .atomic)
  }
}

private final class Other: LocalOther_OtherView {
  let label = UILabel()
  override var view: UIView { label }
  override func update(_ props: Props) { label.text = props.title }
}
