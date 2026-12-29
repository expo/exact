import Foundation
import UniformTypeIdentifiers

/// The filter belongs to the open picker, even if a later scene changes the input.
struct FileFolder: Sendable {
  private let types: [UTType]?
  private let extensions: Set<String>
  var active: Bool { types != nil }

  @MainActor init(_ flags: UInt32, _ accept: String, owner: AnyObject? = nil) {
    guard flags & 512 != 0 else {
      types = nil
      extensions = []
      return
    }
    let tokens = accept.lowercased().split(separator: ",").map {
      $0.trimmingCharacters(in: .whitespacesAndNewlines)
    }
    let suffixes = Set(
      tokens.filter {
        $0.hasPrefix(".") && $0.count > 1 && !$0.contains { "/\\*".contains($0) || $0.isWhitespace }
      })
    extensions = suffixes
    let media = tokens.filter { !suffixes.contains($0) }.joined(separator: ",")
    types = PickedFiles.types(media, owner: owner, fallback: [])
  }

  private func accepts(_ url: URL) -> Bool {
    guard let types else { return false }
    if types.isEmpty && extensions.isEmpty || types.contains(.data) { return true }
    let name = url.lastPathComponent.lowercased()
    if extensions.contains(where: name.hasSuffix) { return true }
    guard let type = UTType(filenameExtension: url.pathExtension) else { return false }
    return types.contains {
      $0 == type || ([.image, .movie, .audio].contains($0) && type.conforms(to: $0))
    }
  }

  struct TooMany: LocalizedError {
    var errorDescription: String? { "Choose a folder with at most 10,000 matching files." }
  }

  static func failure(_ error: Error) -> String { error is TooMany ? "too-many-files" : "" }

  func copy(_ urls: [URL], to directory: URL) throws -> PickedFiles {
    guard active else { return try PickedFiles.copy(urls, to: directory) }
    guard urls.count == 1, let root = urls.first, root.isFileURL else {
      throw CocoaError(.fileReadUnknown)
    }
    let scoped = root.startAccessingSecurityScopedResource()
    defer { if scoped { root.stopAccessingSecurityScopedResource() } }
    var failure: NSError?
    var result: Result<PickedFiles, Error>?
    NSFileCoordinator().coordinate(readingItemAt: root, error: &failure) { url in
      result = Result { try collect(url, directory) }
    }
    if let failure { throw failure }
    guard let result else { throw CocoaError(.fileReadUnknown) }
    return try result.get()
  }

  private func collect(_ root: URL, _ directory: URL) throws
    -> PickedFiles
  {
    let manager = FileManager.default
    let keys: Set<URLResourceKey> = [
      .isSymbolicLinkKey, .isRegularFileKey, .isDirectoryKey, .isReadableKey,
    ]
    let attributes = try root.resourceValues(forKeys: keys)
    guard attributes.isDirectory == true, attributes.isSymbolicLink != true,
      attributes.isReadable == true, !root.lastPathComponent.isEmpty, root.lastPathComponent != "/",
      let entries = manager.enumerator(at: root, includingPropertiesForKeys: Array(keys))
    else { throw CocoaError(.fileReadUnknown) }

    var files: [(URL, String)] = []
    for case let url as URL in entries {
      let values = try url.resourceValues(forKeys: keys)
      guard values.isSymbolicLink != true, values.isReadable != false else {
        entries.skipDescendants()
        continue
      }
      guard values.isRegularFile == true, accepts(url) else { continue }
      guard files.count < 10_000 else { throw TooMany() }
      let name = url.pathComponents.suffix(entries.level + 1).joined(separator: "/")
      files.append((url, name))
    }
    files.sort { $0.1.utf16.lexicographicallyPrecedes($1.1.utf16) }
    try manager.createDirectory(at: directory, withIntermediateDirectories: true)
    do {
      let parts = try files.enumerated().map { index, entry in
        try PickedFiles.Part(entry.0, at: index, in: directory, relativePath: entry.1)
      }
      return PickedFiles(directory: directory, parts: parts)
    } catch {
      try? manager.removeItem(at: directory)
      throw error
    }
  }
}
