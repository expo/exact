import UIKit

@MainActor private let pendingShare = NSObject()

@MainActor @discardableResult
func receiveSharedText(_ screen: ScreenController, foreground: Bool) -> Task<Void, Never>? {
  // Only an early foreground entry needs a marker on the controller until its first layout.
  let key = Unmanaged.passUnretained(pendingShare).toOpaque()
  guard foreground || objc_getAssociatedObject(screen, key) != nil else { return nil }
  guard let view = screen.soleSession else {
    objc_setAssociatedObject(screen, key, true, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return nil
  }
  objc_setAssociatedObject(screen, key, nil, .OBJC_ASSOCIATION_ASSIGN)
  guard view.session != nil, view.failure == nil else { return nil }
  return Task.detached { [weak view] in
    do {
      try await ShareInbox.shared(shareGroup).deliver { text in
        guard
          let value = text.addingPercentEncoding(
            withAllowedCharacters: CharacterSet(
              charactersIn:
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~"))
        else { return false }
        return await MainActor.run { [weak view] in
          guard let view, view.session != nil, view.failure == nil,
            let scene = view.window?.windowScene, scene.activationState != .background
          else { return false }
          view.open(sharePrefix + value)
          return view.failure == nil
        }
      }
    } catch {
      NSLog("Cannot deliver shared text. Check the App Group and reopen the app.")
    }
  }
}
