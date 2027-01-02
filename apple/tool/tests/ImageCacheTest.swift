import Foundation

@MainActor protocol ExactModule {}
struct CallContext {}
struct LocalImageCache_ClearImageCacheArgs {}

@main struct ImageCacheTest {
  static func main() throws {
    let files = FileManager.default
    let root = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? files.removeItem(at: root) }
    precondition(ImageCacheModule.clear(in: root) == 0)
    for (path, size) in [
      ("exact-image-cache/public/a.exic", 300), ("exact-image-cache/someone/b.exic", 20),
      ("exact-image-cache/public/folder.exic/note", 1),
      ("exact-image-cache/public/c.tmp", 7), ("other/d.exic", 7),
    ] {
      let file = root.appendingPathComponent(path)
      try files.createDirectory(
        at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
      try Data(count: size).write(to: file)
    }
    try files.createSymbolicLink(
      at: root.appendingPathComponent("exact-image-cache/link"),
      withDestinationURL: root.appendingPathComponent("other"))
    precondition(ImageCacheModule.clear(in: root) == 320)
    precondition(ImageCacheModule.clear(in: root) == 0)
    // A picture that is being written and the app's other files stay.
    for path in [
      "exact-image-cache/public/c.tmp", "other/d.exic", "exact-image-cache/public/folder.exic/note",
    ] {
      precondition(files.fileExists(atPath: root.appendingPathComponent(path).path), path)
    }
  }
}
