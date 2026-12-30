import Foundation

@MainActor class ExactModule { func destroy() {} }
struct CallContext {}
struct LocalKvStorage_GetItemArgs {
  let key: String
  let persistent: Bool
}
struct LocalKvStorage_SetItemArgs {
  let key: String
  let value: String
  let persistent: Bool
}
typealias LocalKvStorage_RemoveItemArgs = LocalKvStorage_GetItemArgs
struct LocalKvStorage_ListKeysArgs {
  let prefix: String
  let persistent: Bool
}

@main struct Test {
  @MainActor static func main() async throws {
    let first = KvStorageModule()
    let second = KvStorageModule()
    let call = CallContext()
    func write(_ key: String, _ value: String, _ persistent: Bool) async throws {
      let saved = try await first.setItem(
        context: call, args: .init(key: key, value: value, persistent: persistent))
      precondition(saved)
    }
    func read(_ session: KvStorageModule, _ key: String, _ persistent: Bool, _ expected: String?)
      async throws
    {
      let value = try await session.getItem(
        context: call, args: .init(key: key, persistent: persistent))
      precondition(value == expected, key)
    }

    try await write("theme:mode", "draft", false)
    try await write("theme:mode", "dark", true)
    try await read(first, "theme:mode", false, "draft")
    try await read(second, "theme:mode", false, nil)
    try await read(second, "theme:mode", true, "dark")
    try await write("theme:mode", "edited", false)
    try await write("theme:mode", "light", true)
    try await read(first, "theme:mode", false, "edited")
    try await read(second, "theme:mode", true, "light")
    for persistent in [true, false] {
      let keys = ["AAA", "aaG", "aaa", String(repeating: "a", count: 191)]
      for key in keys { try await write(key, key, persistent) }
      for key in keys { try await read(first, key, persistent, key) }
      let listed = try await first.listKeys(
        context: call, args: .init(prefix: "aa", persistent: persistent))
      precondition(listed == Array(keys.dropFirst()))
      let longer = try await first.listKeys(
        context: call, args: .init(prefix: "aaa.", persistent: persistent))
      precondition(longer.isEmpty)
      for key in ["", ".hidden", ":bad", "a/b", "a\n", String(repeating: "a", count: 192)] {
        do {
          try await write(key, "bad", persistent)
          preconditionFailure("accepted invalid key")
        } catch CocoaError.fileWriteInvalidFileName {}
      }
      for expected in [true, false] {
        let removed = try await first.removeItem(
          context: call, args: .init(key: "aaa", persistent: persistent))
        precondition(removed == expected)
      }
      try await read(first, "aaa", persistent, nil)
      try await read(first, "AAA", persistent, "AAA")
    }
    first.destroy()
    try await read(first, "theme:mode", false, nil)
    let next = KvStorageModule()
    try await read(next, "theme:mode", false, nil)
    try await read(next, "theme:mode", true, "light")
  }
}
