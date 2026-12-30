import ExactModules
import Foundation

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
    try putPicture(data, on: board, invalid: ClipboardPicture.invalid)
    discardCopy()
  }
}

extension ClipboardPicture {
  static func load(_ name: String) async throws -> Data {
    #if os(macOS)
      let files = ExactAppFiles(
        home: NSHomeDirectory(), mac: (ExactAppFiles.macImageID(), NSTemporaryDirectory()))
    #else
      let files = ExactAppFiles(home: NSHomeDirectory(), mac: nil)
    #endif
    let bytes = try read(name, files: files, bundle: Bundle.main.resourceURL)
    try Task.checkCancellation()
    return try png(bytes).data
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
      return try bytes(file)
    } catch let error as ModuleCallError {
      throw error
    } catch {
      throw ModuleCallError.custom(
        code: "UNREADABLE_SOURCE", message: "Use a file of the app or a picture under assets/")
    }
  }
}
