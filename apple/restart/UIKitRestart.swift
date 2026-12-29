import UIKit

@MainActor func restartWindow(_ old: SessionView, _ commands: ArraySlice<(UInt32, UInt32)>) -> Bool
{
  guard let path = restartRoute(commands) else { return false }
  DispatchQueue.main.async { [weak old] in
    guard let old, old.session != nil,
      let screen = old.window?.rootViewController as? ScreenController,
      let index = screen.sessions.firstIndex(where: { $0 === old })
    else { return }
    old.endEditing(true)
    old.undoManager?.removeAllActions()
    screen.dismiss(animated: false)
    screen.restorationActivity = nil
    screen.location = path
    let cache = answerCache(old)
    old.dispose()
    old.removeFromSuperview()
    afterClearingAnswers(cache) { [weak screen] cleared in
      guard let screen, screen.view.window != nil, screen.sessions.indices.contains(index),
        screen.sessions[index] === old
      else { return }
      guard cleared else {
        let label = UILabel(frame: screen.view.safeAreaLayoutGuide.layoutFrame)
        label.numberOfLines = 0
        label.text = "Cannot clear saved answers. Clear the app cache before signing in."
        screen.view.addSubview(label)
        return
      }
      prepareAppTransport(screen)
      screen.mountSession(index, frame: old.frame, location: path)
    }
  }
  return true
}

@inline(__always) private func answerCache(_: some UIView) -> (DispatchQueue, URL)? { nil }
