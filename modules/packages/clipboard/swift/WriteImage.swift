import ExactModules
import ImageIO
import UniformTypeIdentifiers

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

extension ExactClipboardModule {
  func writeImage(context call: CallContext, args: ExactClipboard_WriteImageArgs) async throws {
    try await writeImage(
      context: call, args: args, to: .general, active: { Self.appIsActive },
      load: ClipboardPicture.load)
  }

  func writeImage(
    context call: CallContext, args: ExactClipboard_WriteImageArgs, to board: ClipboardBoard,
    active: () -> Bool, load: (String) async throws -> Data
  ) async throws {
    let change = board.changeCount
    let data = try await load(args.source)
    try Task.checkCancellation()
    guard call.foreground, active(), context.isLive?() != false,
      board.changeCount == change
    else {
      throw ModuleCallError.declaredRefusal(reason: "The app lost focus or the clipboard changed")
    }
    try putPicture(data, on: board)
    discardCopy()
  }
}

@MainActor func putPicture(_ data: Data, on board: ClipboardBoard) throws {
  #if os(macOS)
    let item = NSPasteboardItem()
    guard item.setData(data, forType: .png) else { throw ClipboardPicture.invalid }
    board.clearContents()
    guard board.writeObjects([item]) else {
      throw ModuleCallError.custom(
        code: "PASTEBOARD_WRITE_FAILED", message: "The pasteboard refused the picture")
    }
  #else
    board.setData(data, forPasteboardType: UTType.png.identifier)
  #endif
}

nonisolated enum ClipboardPicture {
  static let invalid = ModuleCallError.custom(
    code: "INVALID_IMAGE", message: "Choose a readable picture")
  private static let tooLarge = ModuleCallError.custom(
    code: "PAYLOAD_TOO_LARGE", message: "Choose a picture within 64 MiB and 64 million pixels")
  private static let limit = 64 << 20

  static func load(_ name: String) async throws -> Data {
    #if os(macOS)
      let files = ExactAppFiles(
        home: NSHomeDirectory(), mac: (Bundle.main.bundleIdentifier ?? "", NSTemporaryDirectory()))
    #else
      let files = ExactAppFiles(home: NSHomeDirectory(), mac: nil)
    #endif
    let bytes = try read(name, files: files, bundle: Bundle.main.resourceURL)
    try Task.checkCancellation()
    return try png(bytes)
  }

  static func read(_ name: String, files: ExactAppFiles, bundle: URL?) throws -> Data {
    do {
      let file: FileHandle
      if name.hasPrefix("app:/") {
        file = try files.open(name).file
      } else {
        var path = name
        while path.hasPrefix("./") { path.removeFirst(2) }
        guard path.hasPrefix("assets/"), !path.utf8.contains(0), let bundle,
          let url = ExactAppFiles.bundledMedia(path, in: bundle)
        else { throw CocoaError(.fileReadInvalidFileName) }
        file = try FileHandle(forReadingFrom: url)
      }
      defer { try? file.close() }
      var info = stat()
      guard fstat(file.fileDescriptor, &info) == 0, info.st_mode & mode_t(S_IFMT) == mode_t(S_IFREG)
      else { throw CocoaError(.fileReadCorruptFile) }
      guard info.st_size <= limit else { throw tooLarge }
      let size = Int(info.st_size)
      let data = try file.read(upToCount: size + 1) ?? Data()
      guard data.count == size else { throw CocoaError(.fileReadCorruptFile) }
      return data
    } catch let error as ModuleCallError {
      throw error
    } catch {
      throw ModuleCallError.custom(
        code: "UNREADABLE_SOURCE", message: "Use a file of the app or a picture under assets/")
    }
  }

  static func png(_ data: Data) throws -> Data {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let width = properties[kCGImagePropertyPixelWidth] as? Int, width > 0,
      let height = properties[kCGImagePropertyPixelHeight] as? Int, height > 0
    else { throw invalid }
    guard width <= 64_000_000 / height else { throw tooLarge }
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceThumbnailMaxPixelSize: max(width, height),
      kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
      CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete
    else { throw invalid }
    // Keep an upright PNG's original pixels and animation.
    let bytes: Data
    if CGImageSourceGetType(source) == UTType.png.identifier as CFString,
      (properties[kCGImagePropertyOrientation] as? Int ?? 1) == 1
    {
      bytes = data
    } else {
      let output = NSMutableData()
      guard
        let destination = CGImageDestinationCreateWithData(
          output, UTType.png.identifier as CFString, 1, nil)
      else { throw invalid }
      CGImageDestinationAddImage(destination, image, nil)
      guard CGImageDestinationFinalize(destination) else { throw invalid }
      guard output.length <= limit else { throw tooLarge }
      bytes = output as Data
    }
    do {
      return try exactClipboardPNG(Array(bytes))
    } catch {
      throw invalid
    }
  }
}
