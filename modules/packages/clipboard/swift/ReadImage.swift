@_spi(Picker) import ExactAppModules
import ExactModules
import Foundation
import ImageIO
import UniformTypeIdentifiers
import os

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

extension ExactClipboardModule {
  func readImage(context call: CallContext, args _: ExactClipboard_ReadImageArgs) async throws
    -> ClipboardImage
  {
    #if os(macOS)
      let active = NSApp?.isActive == true
    #else
      let active = UIApplication.shared.applicationState == .active
    #endif
    return try await pastePicture(call, active: active)
  }

  func pastePicture(
    _ call: CallContext, active: Bool, board: String? = nil,
    directory: URL? = nil
  ) async throws -> ClipboardImage {
    guard call.foreground, call.userActivation, active, context.isLive?() != false else {
      throw ModuleCallError.declaredRefusal(reason: "Paste needs a press in the foreground")
    }
    let batch = (directory ?? pictureFolder()).appendingPathComponent(UUID().uuidString)
    do {
      let size = try await savePicture(board, batch)
      try Task.checkCancellation()
      guard context.isLive?() != false else {
        throw ModuleCallError.cancelled(requestId: call.requestId)
      }
      guard let size else {
        return ClipboardImage(path: nil, type: nil, width: nil, height: nil)
      }
      let path = "app:/tmp/picked/\(batch.lastPathComponent)/image.png"
      try context.registerPickedFiles(batch, paths: [(path, "png")], for: call)
      return ClipboardImage(
        path: path, type: "image/png", width: Double(size.width), height: Double(size.height))
    } catch {
      try? FileManager.default.removeItem(at: batch)
      throw error
    }
  }
}

private func pictureFolder() -> URL {
  var tmp = FileManager.default.temporaryDirectory
  #if os(macOS)
    tmp.appendPathComponent(ExactAppFiles.macImageID())
  #endif
  return tmp.appendingPathComponent("picked")
}

// A provider can block while it supplies the bytes or while iOS asks for permission.
private func savePicture(_ name: String?, _ batch: URL) async throws -> (
  width: Int, height: Int
)? {
  let cancelled = OSAllocatedUnfairLock(initialState: false)
  return try await withTaskCancellationHandler {
    try await withCheckedThrowingContinuation { reply in
      DispatchQueue.global(qos: .userInitiated).async {
        reply.resume(
          with: Result {
            if cancelled.withLock({ $0 }) { throw CancellationError() }
            guard let png = try picture(name) else { return nil }
            if cancelled.withLock({ $0 }) { throw CancellationError() }
            do {
              try FileManager.default.createDirectory(at: batch, withIntermediateDirectories: true)
              try png.data.write(
                to: batch.appendingPathComponent("image.png"), options: .withoutOverwriting)
            } catch {
              throw ModuleCallError.custom(
                code: "SAVE_FAILED", message: "Cannot save the pasted picture")
            }
            return (png.width, png.height)
          })
      }
    }
  } onCancel: {
    cancelled.withLock { $0 = true }
  }
}

private typealias PicturePNG = (data: Data, width: Int, height: Int)

private func picture(_ name: String?) throws -> PicturePNG? {
  let withheld = ModuleCallError.permissionDenied(detail: "The clipboard picture was withheld")
  let supported = Set(CGImageSourceCopyTypeIdentifiers() as! [String])
  var failure: ModuleCallError?
  func decode(_ types: [String], read: (String) -> Data?) throws -> PicturePNG? {
    let png = UTType.png.identifier
    let candidates = types.filter {
      supported.contains($0) && $0 != UTType.svg.identifier
        && UTType($0)?.conforms(to: .image) == true
    }
    for type in candidates.sorted(by: { $0 == png && $1 != png }) {
      guard let data = read(type) else {
        failure = withheld
        continue
      }
      do {
        return try ClipboardPicture.png(data)
      } catch let error as ModuleCallError where error == ClipboardPicture.invalid {
        failure = failure ?? ClipboardPicture.invalid
      }
    }
    return nil
  }
  #if os(macOS)
    let board = name.map { NSPasteboard(name: .init($0)) } ?? .general
    for item in board.pasteboardItems ?? [] {
      // A copied file can offer its icon as a bitmap.
      if item.types.contains(.fileURL) {
        guard let value = item.string(forType: .fileURL), let url = URL(string: value),
          url.isFileURL, (url.host ?? "").isEmpty,
          let type = UTType(filenameExtension: url.pathExtension),
          type.conforms(to: .image), supported.contains(type.identifier), type != .svg
        else { continue }
        let fd = open(url.path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { continue }
        do {
          let data = try ClipboardPicture.bytes(
            FileHandle(fileDescriptor: fd, closeOnDealloc: true))
          return try ClipboardPicture.png(data)
        } catch let error as ModuleCallError where error == ClipboardPicture.tooLarge {
          throw ClipboardPicture.tooLarge
        } catch { continue }
      }
      if let image = try decode(item.types.map(\.rawValue), read: { item.data(forType: .init($0)) })
      {
        return image
      }
    }
  #else
    let board: UIPasteboard
    if let name {
      guard let named = UIPasteboard(name: .init(name), create: false) else { throw withheld }
      board = named
    } else {
      board = .general
    }
    guard board.hasImages else { return nil }
    guard let items = board.types(forItemSet: nil), !items.isEmpty else { throw withheld }
    for (index, types) in items.enumerated() where !types.contains(UTType.fileURL.identifier) {
      if let image = try decode(
        types,
        read: {
          board.data(forPasteboardType: $0, inItemSet: IndexSet(integer: index))?.first
        })
      {
        return image
      }
    }
  #endif
  if let failure { throw failure }
  return nil
}
