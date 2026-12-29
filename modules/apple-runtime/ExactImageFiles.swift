import ExactModules
import Foundation

extension ExactModuleContext {
  @_spi(Camera) public nonisolated func imageData(_ path: String, for call: CallContext)
    async throws -> Data
  {
    let files: ExactAppFiles
    if path.hasPrefix("app:/tmp/picked/") {
      guard let selection = try await selectedImage(path, call) else {
        throw CocoaError(.fileReadNoSuchFile)
      }
      files = selection
    } else {
      // A grant names a folder by its prefix, and `..` can lead out of that folder.
      guard try await permitsImage(path, for: call),
        !path.utf8.split(separator: UInt8(ascii: "/")).contains(where: {
          $0.elementsEqual("..".utf8)
        })
      else {
        throw ModuleCallError.custom(
          code: "NotAllowedError", message: "Grant fs.read for this picture.")
      }
      #if os(macOS)
        files = ExactAppFiles(
          home: NSHomeDirectory(), mac: (Bundle.main.bundleIdentifier ?? "", NSTemporaryDirectory())
        )
      #else
        files = ExactAppFiles(home: NSHomeDirectory(), mac: nil)
      #endif
    }
    let read = try files.imageBytes(path, limit: 50 * 1024 * 1024)
    guard read.file != nil else { throw CocoaError(.fileReadCorruptFile) }
    return read.data
  }
}
