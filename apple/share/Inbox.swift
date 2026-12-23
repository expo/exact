import Foundation

struct ShareInbox {
  let directory: URL

  init(group: String) throws {
    guard let root = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
    else { throw CocoaError(.fileNoSuchFile) }
    directory = root.appendingPathComponent("Text", isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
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
}
