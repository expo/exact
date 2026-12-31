import ExactModules
import Foundation
import ImageIO

extension ExactClipboardModule {
  func writePng(context call: CallContext, args: ExactClipboard_WritePngArgs) async throws {
    try await writePng(context: call, args: args, to: .general) { Self.appIsActive }
  }

  func writePng(
    context call: CallContext, args: ExactClipboard_WritePngArgs, to board: ClipboardBoard,
    active: () -> Bool
  ) async throws {
    let data = try await picture(args.png)
    try Task.checkCancellation()
    guard call.foreground, active(), context.isLive?() != false else {
      throw ModuleCallError.declaredRefusal(reason: "A copy needs the app in front")
    }
    try putPicture(data, on: board, invalid: invalidPNG)
    discardCopy()
  }
}

private let invalidPNG = ModuleCallError.custom(
  code: "INVALID_PNG", message: "The PNG has no readable image")

// The sanitizer checks chunks and removes metadata. Check that the remaining bytes
// describe an image before replacing the previous pasteboard item.
private nonisolated func picture(_ png: [UInt8]) async throws -> Data {
  let data = try exactClipboardPNG(png)
  guard let source = CGImageSourceCreateWithData(data as CFData, nil),
    CGImageSourceCreateImageAtIndex(source, 0, nil) != nil,
    CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete
  else {
    throw invalidPNG
  }
  return data
}
