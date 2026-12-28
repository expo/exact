import ExactAppModules
import ExactModules
import Foundation

enum WatchRequest: Sendable {
  case start(CallContext, String, Data)
  case cancel(UInt64)
}

enum WatchReply: Sendable {
  case sample(UInt64, Data)
  case finish(UInt64, Bool, Data)

  func deliver(_ raw: UnsafeMutableRawPointer) {
    switch self {
    case .sample(let ticket, let data):
      var changed = false
      _ = data.withUnsafeBytes {
        exact_app_modules_publish(
          raw, ticket, $0.bindMemory(to: UInt8.self).baseAddress, $0.count, &changed)
      }
    case .finish(let ticket, let success, let data):
      _ = data.withUnsafeBytes {
        exact_app_modules_reply(
          raw, ticket, success, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
      }
    }
  }
}

// The driver owns the session pointer. Only copies leave the synchronous callbacks.
func watchRequests(_ session: UnsafeMutableRawPointer, activated: Bool) -> [WatchRequest] {
  var requests = [WatchRequest]()
  withUnsafeMutablePointer(to: &requests) { out in
    exact_app_modules_take(
      session, out, activated,
      {
        raw, ticket, sessionID, generation, owner, gesture, _, _, name, size, bytes, length in
        guard let raw, let name, let bytes else { return }
        let target = String(decoding: UnsafeBufferPointer(start: name, count: size), as: UTF8.self)
        let context = CallContext(
          sessionId: sessionID, generation: generation, owner: owner, requestId: ticket,
          origin: gesture ? .userGesture : .app, userActivation: gesture, foreground: gesture)
        raw.assumingMemoryBound(to: [WatchRequest].self).pointee.append(
          .start(context, target, Data(bytes: bytes, count: length)))
      },
      { raw, ticket in
        raw?.assumingMemoryBound(to: [WatchRequest].self).pointee.append(.cancel(ticket))
      })
  }
  return requests
}

@MainActor
final class WatchProviders {
  private var instances = [ObjectIdentifier: ExactModule]()

  func instance(_ type: ExactModule.Type) -> ExactModule {
    let key = ObjectIdentifier(type)
    if let provider = instances[key] { return provider }
    let provider = type.init(context: ExactModuleContext())
    instances[key] = provider
    return provider
  }

  deinit {
    for provider in instances.values { Task { @MainActor in provider.destroy() } }
  }

}

// A suspended provider must not keep its own cancellation handle alive.
@MainActor
final class WatchModules {
  private let providers = WatchProviders()
  private var tasks = [UInt64: Task<Void, Never>]()

  deinit {
    for task in tasks.values { task.cancel() }
  }

  func run(_ requests: [WatchRequest], post: @escaping @MainActor (WatchEvent) -> Void) {
    for request in requests {
      switch request {
      case .cancel(let id):
        tasks.removeValue(forKey: id)?.cancel()
      case .start(let context, let target, let bytes):
        let id = context.requestId
        tasks[id] = Task { [weak self, providers] in
          guard !Task.isCancelled else { return }
          defer { self?.tasks[id] = nil }
          do {
            let data = try await providers.invoke(
              target, context, bytes,
              { sample in
                guard !Task.isCancelled else { return false }
                post(.reply(.sample(id, sample)))
                return true
              })
            guard !Task.isCancelled else { return }
            post(.reply(.finish(id, true, data)))
          } catch {
            guard !Task.isCancelled else { return }
            let reason: String
            switch error {
            case ModuleCallError.busy: reason = "busy"
            case ModuleCallError.invalidArgument: reason = "invalidArgument"
            case ModuleCallError.permissionDenied: reason = "PermissionDenied"
            default: reason = ""
            }
            post(.reply(.finish(id, false, Data(reason.utf8))))
          }
        }
      }
    }
  }
}
