import AppKit

// The element that heard a press hears its release, also when a sheet covers the element or the
// focus has moved.
@MainActor final class MacHeldKeys {
  private weak var host: SessionView?
  private var held: [UInt16: (owner: ExactSceneTarget, press: NSEvent)] = [:]
  private var waiting: [NSEvent] = []
  private var resigned: NSObjectProtocol?

  func press(_ event: NSEvent, _ owner: ExactSceneTarget, _ host: SessionView) {
    // The queue presses this key again when its turn comes, perhaps at another element.
    if host.shortcutInput.queues({ $0 === event }) { return }
    if let old = held[event.keyCode] {
      if old.owner.node == owner.node, old.owner.generation == owner.generation { return }
      send(event)
    }
    held[event.keyCode] = (owner, event)
    self.host = host
    guard resigned == nil else { return }
    // AppKit sends the release to the app that is active then.
    resigned = NotificationCenter.default.addObserver(
      forName: NSApplication.didResignActiveNotification, object: nil, queue: nil
    ) { [weak self] _ in
      MainActor.assumeIsolated {
        guard let self, let host = self.host else { return }
        for key in self.held.values { self.release(key.press, host) }
      }
    }
  }

  /// A release must not overtake its own press in the worker's queue. The queue can also end
  /// without a replay, so the release does not wait in it.
  func release(_ event: NSEvent, _ host: SessionView) {
    if host.shortcutInput.queues({ $0.type == .keyDown && $0.keyCode == event.keyCode }) {
      waiting.append(event)
    } else {
      send(event)
    }
  }

  func queueMoved(_ host: SessionView) {
    guard !waiting.isEmpty else { return }
    DispatchQueue.main.async { [weak host] in
      guard let host else { return }
      let events = host.heldKeys.waiting
      host.heldKeys.waiting = []
      for event in events { host.heldKeys.release(event, host) }
    }
  }

  private func send(_ event: NSEvent) {
    guard let owner = held.removeValue(forKey: event.keyCode)?.owner, let host,
      let session = host.session, let snapshot = host.snapshot,
      snapshot.node(owner.node)?.generation == owner.generation
    else { return }
    let target = ExactSceneTarget(
      revision: snapshot.header.revision, node: owner.node, generation: owner.generation)
    let value = macKeyboardPayload(event, composing: false, up: true)
    if postAppNativeEvent(session, target, 6, value, snapshot) { host.take() }
  }

  deinit { resigned.map(NotificationCenter.default.removeObserver) }
}
