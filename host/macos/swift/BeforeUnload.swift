// A standalone window and a workspace never own the same review.
@MainActor final class MacUnloadReview {
  private var request: UInt64 = 0
  private var reply: (@MainActor (Bool) -> Void)?
  private var modalPump: Timer?
  private var asking = false

  static func review(_ host: SessionView, quit: (@MainActor (Bool) -> Void)? = nil)
    -> NSApplication.TerminateReply
  {
    let review = host.workspaceStorage as? MacUnloadReview ?? MacUnloadReview()
    host.workspaceStorage = review
    return review.ask(host, quit)
  }

  private func ask(_ host: SessionView, _ quit: (@MainActor (Bool) -> Void)?)
    -> NSApplication.TerminateReply
  {
    guard !asking, reply == nil else { return .terminateCancel }
    asking = true
    defer { asking = false }
    guard host.commitActiveFieldDraft(), let session = host.session,
      let snapshot = host.snapshot, let id = snapshot.all.first(where: { snapshot.parent($0) < 0 }),
      let node = snapshot.node(id)
    else { return .terminateCancel }
    let target = ExactSceneTarget(
      revision: snapshot.header.revision, node: id, generation: node.generation)
    request &+= 1
    var decision = ExactSceneNativeDecision()
    guard
      postAppNativeEventWithRequest(
        session, target, SceneNativeEvent.beforeunload.rawValue, request, "", snapshot),
      exact_session_native_decision(session, &decision), decision.request == request,
      decision.node == id, decision.generation == node.generation
    else {
      host.take()
      return .terminateCancel
    }
    if decision.allowed != 0 {
      host.take()
      return .terminateNow
    }
    if let window = host.window as? ExactWindow, !window.isVisible || window.isMiniaturized {
      showMacWindow(window)
    }
    if macDefersQuit, let quit {
      reply = quit
      // AppKit can hold the main dispatch queue while waiting for the quit reply.
      // Drain completed saves in the nested loop even when their wake is queued.
      let timer = Timer(timeInterval: 0.05, repeats: true) { [weak host] timer in
        MainActor.assumeIsolated {
          guard let host, !host.retired else {
            timer.invalidate()
            return
          }
          advanceMacQuitClock(host)
          if !host.retired { host.take() }
        }
      }
      modalPump = timer
      RunLoop.main.add(timer, forMode: .modalPanel)
    }
    // Apply commands only after the delegate has returned its reply to AppKit.
    RunLoop.main.perform(inModes: [.common, .modalPanel]) { [weak host] in
      MainActor.assumeIsolated { host?.take() }
    }
    return reply == nil ? .terminateCancel : .terminateLater
  }

  static func answer(_ host: SessionView, _ approve: Bool) {
    if let review = host.workspaceStorage as? MacUnloadReview, let reply = review.reply {
      review.modalPump?.invalidate()
      review.modalPump = nil
      review.reply = nil
      reply(approve)
    } else if approve, let window = host.window as? ExactWindow, !hideMacWindowIfKept(window) {
      window.close()
    }
  }
}

@MainActor func allowsMacClose(_ window: ExactWindow) -> Bool {
  guard let host = window.sessionView, !host.retired else { return true }
  return MacUnloadReview.review(host) == .terminateNow
}

@MainActor func answerMacClose(_ host: SessionView, _ approve: Bool) -> Bool {
  MacUnloadReview.answer(host, approve)
  return true
}

@MainActor func reviewMacQuit(_ completion: @escaping @MainActor (Bool) -> Void)
  -> NSApplication.TerminateReply
{
  guard let host = (NSApp.delegate as? ExactMacAppDelegate)?.sessionView, !host.retired else {
    return .terminateNow
  }
  return MacUnloadReview.review(host, quit: completion)
}
