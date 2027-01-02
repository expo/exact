@discardableResult @MainActor func routeMacWindow(
  _ app: ExactMacAppDelegate, _ route: String, _ handle: UnsafeMutableRawPointer
) -> Bool {
  guard let registry = app.windowRegistryStorage as? MacWindowRegistry else { return false }
  let epoch = macProtocolEpoch(handle)
  // A kept mutation can share an app even when there is no choice of window.
  // Let that session answer for every address, including a removed route.
  if !macosHasMultiWindow {
    guard let view = app.sessionView else { return false }
    return view.protocolOpens.receive(route, view, epoch)
  }
  let views = registry.protocolCandidates(epoch: epoch)
  let openings = views.map { $0.snapshot == nil ? $0.startURL as NSString : nil }
  var id: UInt64 = 0
  let valid = withExtendedLifetime(openings) {
    let candidates = zip(views, openings).map {
      ExactWindowCandidate(id: $0.sessionId, opening: $1?.utf8String)
    }
    return Array(route.utf8).withUnsafeBufferPointer {
      macProtocolWindow(handle, $0.baseAddress, $0.count, candidates, candidates.count, &id)
    }
  }
  guard valid, epoch == macProtocolEpoch(handle) else { return false }
  if id != 0 {
    guard let view = views.first(where: { $0.sessionId == id }) else { return false }
    return view.protocolOpens.receive(route, view, epoch)
  }
  let window = registry.openAuxiliaryWindow(
    planData: app.planData, url: route, title: macAppName, size: ExactWindow.openingRect.size,
    reuse: false, epoch: epoch, present: false)
  guard let view = window.sessionView, !view.retired else { return false }
  if macosUsesOrigin && !view.protocolOpens.booted {
    window.close()
    return false
  }
  view.protocolOpens.epoch = epoch
  view.protocolOpens.accepted = true
  view.protocolOpens.finish(view)
  return true
}
