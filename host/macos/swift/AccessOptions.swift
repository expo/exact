import AppKit
import ObjectiveC

/// The advice of an element, the names that Voice Control takes for it, a point that only UIKit
/// reads, and the value of a button. U+0001 stands between them.
private func parts(_ snapshot: Snapshot, _ id: UInt32) -> [Substring] {
  snapshot.sideText(id, .advisorytitle)
    .split(separator: "\u{1}", maxSplits: 3, omittingEmptySubsequences: false)
}

func macAdvice(_ snapshot: Snapshot, _ id: UInt32) -> String { String(parts(snapshot, id)[0]) }

/// Gives VoiceOver and Voice Control what an author wrote, on each object that stands for the
/// control.
@MainActor func applyMacAccessOptions(_ control: NSView, _ snapshot: Snapshot, _ id: UInt32) {
  let options = parts(snapshot, id).dropFirst()
  // The words of a spinner stay until it stops.
  if let value = options.dropFirst(2).first, (control as? SceneControlView)?.showsSpinner != true {
    control.setAccessibilityValue(value.isEmpty ? nil : String(value))
  }
  guard #available(macOS 14, *) else { return }
  let names = options.first?.split(separator: "\n").compactMap(\.removingPercentEncoding)
  MacInputLabels.apply(names, to: control)
  if let cell = (control as? NSControl)?.cell { MacInputLabels.apply(names, to: cell) }
}

// Before the first assignment AppKit can look up the unsupported AXUserInputLabels
// attribute. During AXPress that error can reach the caller even when the press succeeds.
@available(macOS 14, *)
@MainActor private enum MacInputLabels {
  private static let key = unsafeBitCast(MacInputLabels.self, to: UnsafeRawPointer.self)

  static func apply(_ names: [String]?, to element: any NSAccessibilityProtocol) {
    let assigned = objc_getAssociatedObject(element, key) != nil
    let needed = names?.isEmpty == false
    if assigned != needed {
      objc_setAssociatedObject(
        element, key, needed ? true : nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    } else {
      guard assigned, element.accessibilityUserInputLabels() != names else { return }
    }
    element.setAccessibilityUserInputLabels(needed ? names : nil)
  }
}
