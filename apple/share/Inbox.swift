import Foundation

struct ShareInbox {
  let directory: URL

  static func shared(_ group: String) throws -> Self {
    guard let root = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
    else { throw CocoaError(.fileNoSuchFile) }
    let directory = root.appendingPathComponent("Text", isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    return ShareInbox(directory: directory)
  }

  static func text(_ value: NSSecureCoding?) -> String? {
    if let text = value as? NSAttributedString { return text.string }
    if let data = value as? Data, data.count <= 65536 { return String(data: data, encoding: .utf8) }
    return value as? String
  }

  func pending() throws -> [URL] {
    try FileManager.default.contentsOfDirectory(
      at: directory, includingPropertiesForKeys: nil, options: .skipsHiddenFiles
    ).filter { $0.pathExtension == "txt" }
  }

  func save(_ text: String) throws {
    guard !text.isEmpty, text.utf8.count <= 65536 else { throw CocoaError(.fileReadTooLarge) }
    guard try pending().count < 32 else { throw CocoaError(.fileWriteOutOfSpace) }
    let name = "\(Date().timeIntervalSince1970)-\(UUID().uuidString).txt"
    try Data(text.utf8).write(
      to: directory.appendingPathComponent(name), options: [.atomic, .completeFileProtection])
  }

  func deliver(_ open: (String) async -> Bool) async throws {
    for file in try pending().sorted(by: { $0.lastPathComponent < $1.lastPathComponent }) {
      guard let handle = try? FileHandle(forReadingFrom: file) else { continue }
      defer { try? handle.close() }
      // A second foreground transition can race delivery of the first.
      guard flock(handle.fileDescriptor, LOCK_EX | LOCK_NB) == 0,
        FileManager.default.fileExists(atPath: file.path)
      else { return }
      guard let data = try handle.read(upToCount: 65537), data.count <= 65536,
        let text = String(data: data, encoding: .utf8)
      else {
        try FileManager.default.removeItem(at: file)
        continue
      }
      if await open(text) { try FileManager.default.removeItem(at: file) }
      return
    }
  }
}
