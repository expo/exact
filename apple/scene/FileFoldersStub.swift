import Foundation

struct FileFolder: Sendable {
  init(_: UInt32, _: String, owner: AnyObject? = nil) {}
  var active: Bool { false }
  static func failure(_: Error) -> String { "" }
  static func announcement(_: Error) -> String { CocoaError(.fileReadUnknown).localizedDescription }
  func copy(_ urls: [URL], to directory: URL) throws -> PickedFiles {
    try PickedFiles.copy(urls, to: directory)
  }
}
