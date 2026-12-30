@MainActor func answerMacURL(_ host: SessionView, _ id: UInt32, _ url: URL?, _ query: Bool) {
  guard let session = host.session, let generation = host.snapshot?.node(id)?.generation else {
    return
  }
  // Even a refusal must wait for the acknowledged command batch to finish.
  func report(_ value: String) {
    DispatchQueue.main.async { [weak host] in
      guard let host, !host.retired, host.session == session, let scene = host.snapshot,
        scene.node(id)?.generation == generation
      else { return }
      let target = ExactSceneTarget(
        revision: scene.header.revision, node: id, generation: generation)
      if postAppNativeEvent(session, target, SceneNativeEvent.urlresult.rawValue, value, scene)
        || !macCoreOffMain
      {
        host.take()
      }
    }
  }
  if query {
    checkMacURL(host, id, url, report)
  } else if let url {
    handoffMacURL(host, url, report)
  } else {
    report("failed")
  }
}
