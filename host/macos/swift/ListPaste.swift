import AppKit

@MainActor private func privatePaste<T>(_: T, _: Snapshot) -> (generation: UInt64, wire: String)? {
  nil
}

extension FlippedDocumentView {
  var hearsPaste: Bool {
    guard let scroll = scrollOwner, let scene = scroll.host?.snapshot,
      let hints: ExactSceneFieldHints = scene.row(scroll.nodeId, .fieldhints),
      hints.editor_events & 4 != 0, let node = scene.node(scroll.nodeId),
      node.flags & SceneFlag.disabled == 0, !scene.inert(node.node)
    else { return false }
    return true
  }

  var offersPaste: Bool {
    guard let host = scrollOwner?.host, macInputWindow(host)?.firstResponder === self else {
      return false
    }
    return hearsPaste && NSPasteboard.general.availableType(from: [.string]) != nil
  }

  @objc func paste(_ sender: Any?) {
    guard offersPaste, let scroll = scrollOwner, let host = scroll.host else { return }
    host.flushPendingFocusOut()
    guard let session = host.session, let scene = host.snapshot,
      let node = scene.node(scroll.nodeId),
      offersPaste
    else { return }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: node.node, generation: node.generation)
    let items = privatePaste(host, scene)
    guard let wire = items?.wire ?? NSPasteboard.general.string(forType: .string).map({ "\0" + $0 })
    else { return }
    if postAppNativeEventWithRequest(
      session, target, SceneNativeEvent.paste.rawValue, items?.generation ?? 0, wire, scene)
      || !macCoreOffMain
    {
      host.take()
    }
  }
}
