import ExactAppModules
import Foundation

import struct ExactModules.CallContext

final class KvStorageModule: ExactModule {
  private var sessionValues: [String: String] = [:]

  func getItem(
    context: CallContext, args: LocalKvStorage_GetItemArgs
  ) async throws -> String? {
    if !args.persistent {
      try KvStore.validate(args.key)
      return sessionValues[args.key]
    }
    let key = args.key
    return try await persistent { try $0.get(key) }
  }

  func setItem(
    context: CallContext, args: LocalKvStorage_SetItemArgs
  ) async throws -> Bool {
    if !args.persistent {
      try KvStore.validate(args.key)
      sessionValues[args.key] = args.value
      return true
    }
    let (key, value) = (args.key, args.value)
    return try await persistent {
      try $0.set(key, value)
      return true
    }
  }

  func removeItem(
    context: CallContext, args: LocalKvStorage_RemoveItemArgs
  ) async throws -> Bool {
    if !args.persistent {
      try KvStore.validate(args.key)
      return sessionValues.removeValue(forKey: args.key) != nil
    }
    let key = args.key
    return try await persistent { try $0.remove(key) }
  }

  func listKeys(
    context: CallContext, args: LocalKvStorage_ListKeysArgs
  ) async throws -> [String] {
    if !args.persistent {
      let prefix = args.prefix
      return sessionValues.keys.filter { $0.hasPrefix(prefix) }.sorted()
    }
    let prefix = args.prefix
    return try await persistent { try $0.list(prefix: prefix) }
  }

  override func destroy() {
    sessionValues.removeAll()
  }

  private func persistent<T: Sendable>(
    _ use: @escaping @Sendable (KvStore) throws -> T
  ) async throws -> T {
    let task = Task.detached { try KvStore.application().locked(use) }
    return try await withTaskCancellationHandler {
      try await task.value
    } onCancel: {
      task.cancel()
    }
  }
}
