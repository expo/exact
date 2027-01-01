import ExactAppModules
import ExactModules
import Foundation

final class ImageCacheModule: ExactModule {
  /// Removes the pictures that the app keeps on disk, and returns their size in bytes. A picture
  /// on the screen stays there.
  func clearImageCache(context _: CallContext, args _: LocalImageCache_ClearImageCacheArgs)
    async throws -> Double
  {
    guard let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
    else { return 0 }
    return await Task.detached { Self.clear(in: caches) }.value
  }

  /// Exact keeps each picture in a file of its own, in one folder for each account.
  nonisolated static func clear(in caches: URL) -> Double {
    let folder = caches.appendingPathComponent("exact-image-cache", isDirectory: true)
    let files = FileManager.default.enumerator(
      at: folder, includingPropertiesForKeys: [.fileSizeKey])
    var freed = 0
    while let file = files?.nextObject() as? URL {
      guard file.pathExtension == "exic" else { continue }
      let size = (try? file.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
      if (try? FileManager.default.removeItem(at: file)) != nil { freed += size }
    }
    return Double(freed)
  }
}
