import ExactModules
import Foundation
import ObjectiveC

@MainActor private final class ScriptStreams {
  static let key = unsafeBitCast(ScriptStreams.self, to: UnsafeRawPointer.self)
  typealias Demand = (stream: AsyncStream<Void>, continuation: AsyncStream<Void>.Continuation)
  var readers = [UInt64: Demand]()

  static func attached(to host: AppModuleHost) -> ScriptStreams? {
    objc_getAssociatedObject(host, key) as? ScriptStreams
  }
}

// Start and the first pull arrive together, before the provider task can run.
func pullModuleStream(_ view: SessionView, _ id: UInt64, _ size: Int) -> Bool {
  guard size == 0 else { return false }
  MainActor.assumeIsolated {
    guard let host = AppModuleHost.attached(to: view), host.requests[id] != nil else { return }
    let reads = ScriptStreams.attached(to: host) ?? ScriptStreams()
    if let demand = reads.readers[id] {
      demand.continuation.yield(())
    } else {
      objc_setAssociatedObject(host, ScriptStreams.key, reads, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      reads.readers[id] = AsyncStream.makeStream(bufferingPolicy: .bufferingNewest(1))
    }
  }
  return true
}

@MainActor func finishModuleStream(_ host: AppModuleHost?, _ id: UInt64) {
  guard let host else { return }
  ScriptStreams.attached(to: host)?.readers.removeValue(forKey: id)?.continuation.finish()
}

@MainActor func invokeAppModule(
  _ host: AppModuleHost, _ target: String, _ context: CallContext, _ bytes: Data,
  _ publish: @MainActor (Data) -> Bool = { _ in false }
) async throws -> Data {
  let id = context.requestId
  let demand = ScriptStreams.attached(to: host)?.readers[id]
  let last = try await invokeStreamingModule(host, target, context, bytes) { sample in
    guard publish(sample) else { return false }
    guard let demand else { return true }
    for await _ in demand.stream { return true }
    return false
  }
  // Empty data cannot be a JSON sample. A loop can end before its first value,
  // while a Contract resource needs a value to keep.
  if last.isEmpty && demand == nil {
    throw ModuleCallError.declaredRefusal(reason: "empty stream")
  }
  return last
}
