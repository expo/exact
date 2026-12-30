// A Mac window can stay visible while another application is active. In that case
// the page's visibility task has no transition to observe.
@MainActor final class MacURLQueries: NSObject {
  var canOpen: (URL) -> Bool = { NSWorkspace.shared.urlForApplication(toOpen: $0) != nil }
  private weak var host: SessionView?
  private(set) var requests: [UInt32: (generation: UInt32, url: URL)] = [:]
  private var refreshOnActivation = false

  func stop() {
    NotificationCenter.default.removeObserver(self)
    host = nil
    requests.removeAll()
    refreshOnActivation = false
  }

  func check(_ host: SessionView, _ id: UInt32, _ url: URL?, _ report: (String) -> Void) {
    guard let url, let node = host.snapshot?.node(id) else {
      requests[id] = nil
      return report("unavailable")
    }
    if self.host == nil {
      self.host = host
      let center = NotificationCenter.default
      center.addObserver(
        self, selector: #selector(resign), name: NSApplication.didResignActiveNotification,
        object: NSApp)
      center.addObserver(
        self, selector: #selector(activate), name: NSApplication.didBecomeActiveNotification,
        object: NSApp)
    }
    requests[id] = (node.generation, url)
    report(canOpen(url) ? "available" : "unavailable")
  }

  func prune(_ scene: Snapshot, _ removed: [UInt32], _ whole: Bool) {
    if whole {
      requests = requests.filter { scene.node($0.key)?.generation == $0.value.generation }
    } else {
      for id in removed { requests[id] = nil }
    }
  }

  func cancelRefresh() {
    refreshOnActivation = false
  }

  private var visibleHost: SessionView? {
    guard let host, !host.retired, host.window?.isVisible == true,
      !host.windowPage.sample(host).hidden
    else { return nil }
    return host
  }

  @objc private func resign() {
    refreshOnActivation = !requests.isEmpty && visibleHost != nil
  }

  @objc private func activate() {
    guard refreshOnActivation else { return }
    refreshOnActivation = false
    guard let host = visibleHost else { return }
    for (id, request) in requests where host.snapshot?.node(id)?.generation == request.generation {
      answerMacURL(host, id, request.url, true)
    }
  }
}
