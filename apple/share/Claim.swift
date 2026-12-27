import Foundation

@MainActor private final class ShareClaim {
  let file: URL
  let id: String
  var removing = false
  var removed = false

  init?(_ file: URL) {
    // The sequence can restart when the inbox empties. The UUID belongs to the save.
    let name = file.deletingPathExtension().lastPathComponent
    guard let uuid = UUID(uuidString: String(name.suffix(36))) else { return nil }
    self.file = file
    id = uuid.uuidString
  }
}

extension SessionView: ExactShareReceiver {
  fileprivate var shareClaim: ShareClaim? {
    get { objc_getAssociatedObject(self, shareKey) as? ShareClaim }
    set { objc_setAssociatedObject(self, shareKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
  }

  func acknowledgeShare(_ id: String) async throws -> Bool {
    guard let claim = shareClaim, !claim.removing, !claim.removed, id == claim.id else {
      return false
    }
    claim.removing = true
    defer { claim.removing = false }
    let file = claim.file
    try await Task.detached { try FileManager.default.removeItem(at: file) }.value
    claim.removed = true
    return true
  }

  func openNextShare() async throws -> Bool? {
    // The app can acknowledge the next share before the delivery returns, so compare the claims.
    let last = shareClaim
    await deliverShare(self).value
    if shareClaim !== last { return true }
    let empty = try await Task.detached {
      try ShareInbox.shared(shareGroup).pending().isEmpty
    }.value
    return empty ? false : nil
  }
}

@MainActor func awaitingShareAcknowledgement(_ view: SessionView) -> Bool {
  view.shareClaim.map { !$0.removed } ?? false
}

@MainActor func openShare(_ view: SessionView, _ location: String, _ file: URL) -> Bool {
  guard let claim = ShareClaim(file) else { return false }
  let separator = location.contains("?") ? "&" : "?"
  view.open(location + separator + "shareId=" + claim.id)
  if view.failure == nil { view.shareClaim = claim }
  return false
}
