import Darwin
import Foundation

struct KvStore {
  let root: URL
  private let manager = FileManager.default

  func locked<T>(_ use: (KvStore) throws -> T) throws -> T {
    try manager.createDirectory(at: root, withIntermediateDirectories: true)
    let fd = open(root.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW)
    guard fd >= 0 else { throw CocoaError(.fileReadNoPermission) }
    defer { close(fd) }
    guard flock(fd, LOCK_EX) == 0 else { throw CocoaError(.fileLocking) }
    try Task.checkCancellation()
    return try use(self)
  }

  static func application() throws -> KvStore {
    guard let id = Bundle.main.bundleIdentifier else { throw CocoaError(.fileWriteInvalidFileName) }
    let base = try FileManager.default.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    return KvStore(root: base.appendingPathComponent(id + ".kv", isDirectory: true))
  }

  static func validate(_ key: String) throws {
    guard key.utf8.count <= 191,
      key.range(of: #"\A[A-Za-z0-9_-][A-Za-z0-9._:-]*\z"#, options: .regularExpression) != nil
    else { throw CocoaError(.fileWriteInvalidFileName) }
  }

  // Preserve case on a case-insensitive volume. A hex digit per four letters keeps
  // even the longest key and its suffix within a single filename.
  private func filename(_ key: String) -> String {
    var bits = [UInt8](repeating: 0, count: (key.utf8.count + 3) / 4)
    for (index, byte) in key.utf8.enumerated() where (65...90).contains(byte) {
      bits[index / 4] |= 1 << (index % 4)
    }
    return key + "." + bits.map { String($0, radix: 16) }.joined()
  }

  private func file(_ key: String) throws -> (URL, Bool) {
    try Self.validate(key)
    let path = root.appendingPathComponent(filename(key))
    do {
      let attrs = try manager.attributesOfItem(atPath: path.path)
      guard attrs[.type] as? FileAttributeType == .typeRegular else {
        throw CocoaError(.fileReadNoPermission)
      }
      return (path, true)
    } catch CocoaError.fileReadNoSuchFile {
      return (path, false)
    }
  }

  func get(_ key: String) throws -> String? {
    let (path, exists) = try file(key)
    guard exists else { return nil }
    return try String(contentsOf: path, encoding: .utf8)
  }

  func set(_ key: String, _ value: String) throws {
    let (path, _) = try file(key)
    try Data(value.utf8).write(to: path, options: .atomic)
  }

  func remove(_ key: String) throws -> Bool {
    let (path, exists) = try file(key)
    if exists { try manager.removeItem(at: path) }
    return exists
  }

  func list(prefix: String) throws -> [String] {
    try manager.contentsOfDirectory(atPath: root.path).compactMap { name in
      guard let dot = name.lastIndex(of: ".") else { return nil }
      let key = String(name[..<dot])
      guard key.hasPrefix(prefix), filename(key) == name, try file(key).1 else {
        return nil
      }
      return key
    }.sorted()
  }
}
