import AppKit

struct MacPageZoom {
  @inline(__always) var factor: CGFloat { 1 }
  @inline(__always) func insets(_ safe: NSEdgeInsets) -> NSEdgeInsets { safe }
}
@MainActor @inline(__always) func macWindowInsets(_ view: NSView) -> NSEdgeInsets {
  view.safeAreaInsets
}
@inline(__always) func macRasterScale(_ view: NSView, _ backing: CGFloat) -> CGFloat { backing }
@inline(__always) func applyMacPageZoom(_: NSView, _: UInt32, _: UInt32) {}
