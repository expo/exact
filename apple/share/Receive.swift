import UIKit

@MainActor func shareReceiver(_: ScreenController.Type) -> ShareReceiver { ShareReceiver() }

@MainActor final class ShareReceiver {
  private var waitingForLayout = false

  @discardableResult
  func receive(_ screen: ScreenController, foreground: Bool) -> Task<Void, Never>? {
    guard foreground || waitingForLayout else { return nil }
    waitingForLayout = screen.soleSession == nil
    guard let view = screen.soleSession, view.session != nil, view.failure == nil else {
      return nil
    }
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
}
