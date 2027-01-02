@MainActor final class AppProtocolOpens {
  var epoch: UInt64 = 0
  var booted = false
  var idle: Bool { !accepted && waiting == 0 && pending.isEmpty }
  var accepted = false
  var waiting: UInt64 = 0
  private(set) var pending: [String] = []

  private func reset(to epoch: UInt64) {
    pending.removeAll()
    waiting = 0
    accepted = false
    self.epoch = epoch
  }

  @discardableResult func receive(_ url: String, _ view: SessionView, _ epoch: UInt64) -> Bool {
    guard !view.retired, epoch == protocolEpoch(view) else { return false }
    if self.epoch != epoch { reset(to: epoch) }
    pending.append(url)
    return pending.count > 1 || submit(view)
  }

  @discardableResult private func submit(_ view: SessionView) -> Bool {
    guard !accepted, waiting == 0, let url = pending.first, !view.retired,
      view.firstFrameTime != nil,
      let session = view.session, epoch == protocolEpoch(view)
    else { return true }
    // A full worker queue requests a wake. Leave the URL first in line until then.
    guard send(session, url) else { return true }
    pending.removeFirst()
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
    guard accepted || waiting != 0 || !pending.isEmpty else { return }
    let current = protocolEpoch(view)
    guard epoch == current, !view.retired else { return reset(to: current) }
    guard view.firstFrameTime != nil, let win = view.window as? ExactWindow else { return }
    if accepted {
      accepted = false
      win.displayIfNeeded()
      showMacWindow(win)
    }
    if waiting == 0, !pending.isEmpty {
      DispatchQueue.main.async { [weak view] in
        if let view { self.submit(view) }
      }
    }
  }
}
