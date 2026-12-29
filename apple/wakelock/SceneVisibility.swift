#if canImport(UIKit)
  import UIKit

  extension WindowVisibility {
    static func notifications() -> [Notification.Name] {
      [
        UIScene.willEnterForegroundNotification, UIScene.didActivateNotification,
        UIScene.didEnterBackgroundNotification, UIScene.didDisconnectNotification,
      ]
    }

    static func scene(_ view: SessionView) -> UIWindowScene? {
      var window = view.window
      #if NAVIGATION
        window = window ?? view.modals.presentedWindow
      #endif
      return window?.windowScene
    }

    static func foreground(_ view: SessionView) -> Bool {
      guard let state = scene(view)?.activationState else { return false }
      return state == .foregroundActive || state == .foregroundInactive
    }
  }
#endif
