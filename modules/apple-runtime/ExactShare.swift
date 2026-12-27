import ExactModules

@MainActor public protocol ExactShareReceiver: AnyObject {
  func acknowledgeShare(_ id: String) async throws -> Bool
  /// Nil means that a share waits but cannot open now.
  func openNextShare() async throws -> Bool?
}

extension ExactModuleContext {
  /// Call after committing the share. Only the open share in this session can be removed.
  public func acknowledgeShare(_ id: String, for call: CallContext) async throws -> Bool {
    guard let receiver = try sdk(call).anchor as? ExactShareReceiver else { return false }
    return try await receiver.acknowledgeShare(id)
  }

  /// True only when this call opens a share. False means that the inbox is empty.
  /// Throws `busy` if the session has no receiving view, the open share still awaits
  /// acknowledgement, or the next share cannot open. An expired call throws `cancelled`.
  public func openNextShare(for call: CallContext) async throws -> Bool {
    let receiver = try sdk(call).anchor as? ExactShareReceiver
    guard let opened = try await receiver?.openNextShare() else {
      throw ModuleCallError.busy(resource: "share")
    }
    return opened
  }
}
