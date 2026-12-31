import AppKit

// An app without `user-select` links these in the place of the text selection.
struct MacPaintedSelection {}
extension SceneTextView {
  @inline(__always) var paintsSelection: Bool { false }
  @inline(__always) func withdrawSelection() {}
  @inline(__always) func takesSelection(_: NSPoint) -> Bool { false }
  @inline(__always) func fillSelection(in _: CGContext) {}
}
@inline(__always) func macShowsBeam(_: NSView?) -> Bool { false }
@inline(__always) func refreshMacPageSelection(_: SessionView) {}
@MainActor enum MacParagraph {
  @inline(__always) static func display(_ reader: NSTextView, _ text: NSAttributedString) {}
  @inline(__always) static func reader(_ view: SceneTextView) -> NSTextView? { nil }
  @inline(__always) static func isReader(_ view: NSView) -> Bool { false }
  @inline(__always) static func configure(
    _ host: SessionView, _ view: SceneTextView, _ snapshot: Snapshot, _ id: UInt32, _ enabled: Bool,
    _ pointerNone: Bool
  ) {}
}
