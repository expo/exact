import Foundation

struct ShareFiles {
  private var paths: [(before: Int, path: String)] = []

  mutating func read(_ kind: UInt32, _ argument: UInt32) -> Bool {
    if kind == 132 {
      paths.append((Int(argument), ""))
    } else {
      guard !paths.isEmpty, let scalar = Unicode.Scalar(argument) else { return false }
      paths[paths.count - 1].path.unicodeScalars.append(scalar)
    }
    return true
  }

  @MainActor func insert(
    into items: inout [Any], pictures: Int, mac: Bool, item: (URL) -> Any
  ) throws -> (@MainActor () -> Void)? {
    guard !paths.isEmpty else { return nil }
    guard let resources = Bundle.main.resourceURL else { throw CocoaError(.fileNoSuchFile) }
    let roots = ExactAppFiles(
      home: NSHomeDirectory(),
      mac: mac ? (Bundle.main.bundleIdentifier ?? "", NSTemporaryDirectory()) : nil)
    let copies = try ShareCopies(roots, resources: resources)
    let base = items.count - pictures
    for (offset, entry) in paths.enumerated() {
      guard entry.before <= pictures else { throw CocoaError(.fileReadCorruptFile) }
      items.insert(item(try copies.capture(entry.path)), at: base + offset + entry.before)
    }
    return { copies.retire() }
  }
}
