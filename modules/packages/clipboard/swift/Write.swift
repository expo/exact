import ExactModules
import Foundation
import UniformTypeIdentifiers

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

extension ExactClipboardModule {
  /// Replaces the clipboard with one item in several forms, the richest first. `expiresIn` is in
  /// milliseconds. macOS has no expiry, and its build refuses the option.
  func write(
    _ forms: KeyValuePairs<UTType, String>, for call: CallContext, expiresIn: Double? = nil,
    localOnly: Bool? = nil
  ) throws {
    try Task.checkCancellation()
    #if os(macOS)
      let inFront = NSApp.isActive
    #else
      let inFront = UIApplication.shared.applicationState == .active
    #endif
    guard call.foreground, inFront || call.userActivation else {
      throw ModuleCallError.declaredRefusal(reason: "A copy needs the app in front")
    }
    #if os(macOS)
      let item = NSPasteboardItem()
      let taken = forms.allSatisfy { item.setString($1, forType: .init($0.identifier)) }
      let board = NSPasteboard.general
      // The board is cleared only once the item holds every form.
      if taken { board.prepareForNewContents(with: localOnly == true ? .currentHostOnly : []) }
      guard taken, board.writeObjects([item]) else {
        throw ModuleCallError.custom(
          code: "PASTEBOARD_WRITE_FAILED", message: "The pasteboard refused the copy")
      }
    #else
      var options: [UIPasteboard.OptionsKey: Any] = [.localOnly: localOnly == true]
      if let expiresIn {
        guard expiresIn > 0 else {
          throw ModuleCallError.invalidArgument(field: "expiresIn", detail: "Not above zero")
        }
        options[.expirationDate] = Date(timeIntervalSinceNow: expiresIn / 1000)
      }
      let item = forms.map { ($0.identifier, $0 == .url ? URL(string: $1) as Any : $1) }
      UIPasteboard.general.setItems([Dictionary(uniqueKeysWithValues: item)], options: options)
    #endif
  }
}
