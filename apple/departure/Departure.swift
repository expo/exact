import ObjectiveC
import UIKit

@MainActor private final class DeparturePrompt {
  static let key = unsafeBitCast(DeparturePrompt.self, to: UnsafeRawPointer.self)
  let ticket: UInt64
  let alert = UIAlertController(
    title: "Discard unsaved changes?", message: "Your edits to this draft will be lost.",
    preferredStyle: .alert)

  init(_ host: SessionView, _ session: UnsafeMutableRawPointer, _ ticket: UInt64) {
    self.ticket = ticket
    let answer = { [weak host] (leave: Bool) in
      guard let host, host.session == session else { return }
      if !exact_session_answer_departure(session, ticket, leave) {
        host.refuse(host.sessionError())
      }
      host.take()
    }
    alert.addAction(UIAlertAction(title: "Keep Editing", style: .cancel) { _ in answer(false) })
    alert.addAction(UIAlertAction(title: "Discard", style: .destructive) { _ in answer(true) })
  }
}

@MainActor func syncDeparture(_ host: SessionView) {
  guard let session = host.session else { return }
  let ticket = exact_session_departure(session)
  let key = DeparturePrompt.key
  if let previous = objc_getAssociatedObject(host, key) as? DeparturePrompt {
    guard previous.ticket != ticket else { return }
    objc_setAssociatedObject(host, key, nil, .OBJC_ASSOCIATION_ASSIGN)
    if !previous.alert.isBeingDismissed { previous.alert.dismiss(animated: false) }
  }
  guard ticket != 0, let root = host.window?.rootViewController else { return }
  var owner = root
  while true {
    if owner.isBeingPresented || owner.isBeingDismissed || owner.transitionCoordinator != nil {
      retryPresentation(owner, from: root) { [weak host] in
        if let host { syncDeparture(host) }
      }
      return
    }
    guard let next = owner.presentedViewController else { break }
    owner = next
  }
  let prompt = DeparturePrompt(host, session, ticket)
  objc_setAssociatedObject(host, key, prompt, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  owner.present(prompt.alert, animated: true)
}
