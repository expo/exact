@MainActor final class AppProtocolOpens {
  var epoch: UInt64 = 0
  /// A collection session answers its first open before its first frame.
  var booted = false
  var accepted = false
  /// The engine has an open whose answer has not shown a window yet.
  private var asked = false
  var waiting: UInt64 = 0
  private(set) var pending: [String] = []
  var idle: Bool { !accepted && !asked && pending.isEmpty }

  private func reset(to epoch: UInt64) {
    pending.removeAll()
    waiting = 0
    (accepted, asked) = (false, false)
    self.epoch = epoch
  }

  @discardableResult func receive(_ url: String, _ view: SessionView, _ epoch: UInt64) -> Bool {
    guard !view.retired, epoch == protocolEpoch(view) else { return false }
    if self.epoch != epoch { reset(to: epoch) }
    pending.append(url)
    return pending.count > 1 || submit(view)
  }

  @discardableResult private func submit(_ view: SessionView) -> Bool {
    guard !accepted, !asked, waiting == 0, let url = pending.first, !view.retired,
      view.firstFrameTime != nil,
      let session = view.session, epoch == protocolEpoch(view)
    else { return true }
    // A full worker queue requests a wake. Leave the URL first in line until then.
    guard send(session, url) else { return true }
    pending.removeFirst()
    asked = true
    if accepted {
      view.take()
    } else if waiting == 0 {
      view.presentRefusal(view.sessionError())
      finish(view)
      return false
    }
    return true
  }

  func finish(_ view: SessionView) {
    guard !idle else { return }
    let current = protocolEpoch(view)
    guard epoch == current, !view.retired else { return reset(to: current) }
    guard view.firstFrameTime != nil, let win = view.window as? ExactWindow else { return }
    if waiting == 0 {
      // The only window also shows the page that it kept after a refusal.
      if accepted || asked && !macosHasMultiWindow { showMacWindow(win) }
      (accepted, asked) = (false, false)
    }
    if waiting == 0, !pending.isEmpty {
      DispatchQueue.main.async { [weak view] in
        if let view { self.submit(view) }
      }
    }
  }
}
