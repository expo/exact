import ExactAppModules
import ExactModules
import Foundation

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

/// Answers `readText`. The host writes through `ExactClipboard.swift`.
final class ExactClipboardModule: ExactModule {
  func readText(
    context call: CallContext, args _: ExactClipboard_ReadTextArgs
  ) async throws -> ClipboardText {
    // The read waits for the app that copied the text, and on iOS for the person's permission.
    let text = try await withCheckedThrowingContinuation { reply in
      DispatchQueue.global(qos: .userInitiated).async {
        reply.resume(with: Result { try firstText() })
      }
    }
    return ClipboardText(text: text)
  }
}

/// The first text that is not empty. An item's types can be read without permission, so text
/// that is offered and then withheld was denied.
private func firstText() throws -> String? {
  #if os(macOS)
    var texts: [String] = []
    var denied = false
    for item in NSPasteboard.general.pasteboardItems ?? [] {
      // Some apps offer a web address only as a URL. `availableType` would also take a file's URL.
      guard let type = [.string, .URL].first(where: item.types.contains) else { continue }
      if let text = item.string(forType: type) { texts.append(text) } else { denied = true }
    }
  #else
    let board = UIPasteboard.general
    // Without text to read, iOS has nothing to ask the person.
    guard board.hasStrings else { return nil }
    let texts = board.strings ?? []
    let denied = texts.isEmpty
  #endif
  guard let text = texts.first(where: { !$0.isEmpty }) else {
    if denied {
      throw ModuleCallError.custom(
        code: "PERMISSION_DENIED", message: "The clipboard's text was not allowed to be read")
    }
    return nil
  }
  guard text.utf8.count <= 1 << 20 else {
    throw ModuleCallError.custom(
      code: "PAYLOAD_TOO_LARGE", message: "The clipboard holds more than 1 MiB of text")
  }
  return text
}
