@MainActor func openMacProtocol(_ app: ExactMacAppDelegate, _ route: String) {
  guard let registry = app.windowRegistryStorage as? MacWindowRegistry,
    let handle = app.appHandle
  else { return }
  let epoch = exact_app_auth_epoch(handle)
  let views = registry.protocolCandidates(epoch: epoch)
  let openings = views.map { $0.snapshot == nil ? $0.startURL as NSString : nil }
  var id: UInt64 = 0
  let valid = withExtendedLifetime(openings) {
    let candidates = zip(views, openings).map {
      ExactWindowCandidate(id: $0.sessionId, opening: $1?.utf8String)
    }
    return Array(route.utf8).withUnsafeBufferPointer {
      exact_app_protocol_window(handle, $0.baseAddress, $0.count, candidates, candidates.count, &id)
    }
  }
  guard valid, epoch == exact_app_auth_epoch(handle) else { return }
  if id != 0 {
    if let view = views.first(where: { $0.sessionId == id }) {
      view.protocolOpens.receive(route, view, epoch)
    }
    return
  }
  let window = registry.openAuxiliaryWindow(
    planData: app.planData, url: route, title: macAppName, size: ExactWindow.openingRect.size,
    reuse: false, epoch: epoch, present: false)
  guard let view = window.sessionView, !view.retired else { return }
  view.protocolOpens.epoch = epoch
  view.protocolOpens.accepted = true
  view.protocolOpens.finish(view)
}

@MainActor final class AppProtocolOpens {
  var epoch: UInt64 = 0
  var accepted = false
  var waiting: UInt64 = 0
  private var pending: [String] = []

  func receive(_ url: String, _ view: SessionView, _ epoch: UInt64) {
    guard !view.retired, epoch == exact_app_auth_epoch(view.appHandle) else { return }
    if self.epoch != epoch {
      pending.removeAll()
      accepted = false
      waiting = 0
      self.epoch = epoch
    }
    guard waiting == 0, view.firstFrameTime != nil, let session = view.session else {
      pending.append(url)
      return
    }
    if send(session, url) { view.take() }
  }

  func finish(_ view: SessionView) {
    guard accepted || !pending.isEmpty, !view.retired, view.firstFrameTime != nil,
      let win = view.window as? ExactWindow,
      epoch == exact_app_auth_epoch(view.appHandle)
    else { return }
    if accepted {
      accepted = false
      showMacWindow(win)
    }
    if waiting == 0, !pending.isEmpty {
      let batch = pending
      pending.removeAll()
      DispatchQueue.main.async { [weak view, epoch] in
        guard let view else { return }
        for url in batch { self.receive(url, view, epoch) }
      }
    }
  }
}
