import ExactModules
import Foundation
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
