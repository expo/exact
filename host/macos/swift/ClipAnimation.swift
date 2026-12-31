extension RangeClipView {
  // AppKit cancels a bounds animation if the first display moves the clip onto a pixel.
  func alignRevealStart(in scroll: NSScrollView, range: CGRect) {
    let current = bounds
    var start = scroll.backingAlignedRect(current, options: .alignAllEdgesNearest).origin
    guard start != current.origin else { return }
    let inside = scroll.backingAlignedRect(range, options: .alignAllEdgesInward)
    // Keep a resting clip in range when a pixel fits. Leave elastic travel to AppKit.
    if current.minX >= range.minX, current.minX <= range.maxX, inside.minX <= range.maxX {
      start.x = min(inside.maxX, max(inside.minX, start.x))
    }
    if current.minY >= range.minY, current.minY <= range.maxY, inside.minY <= range.maxY {
      start.y = min(inside.maxY, max(inside.minY, start.y))
    }
    // If one axis contains no pixel, clamping it would cancel motion on both axes.
    super.scroll(to: start)
    // Aligning the moved clip can still change the last digit, which cancels the animation too.
    super.scroll(to: scroll.backingAlignedRect(bounds, options: .alignAllEdgesNearest).origin)
  }
}

@MainActor func movePosition(_ scroll: SceneScrollView, _ point: CGPoint, _ smooth: Bool) {
  if smooth, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion,
    let clip = scroll.contentView as? RangeClipView
  {
    clip.alignRevealStart(in: scroll, range: clip.scrollRange)
    clip.animator().setBoundsOrigin(point)
  } else {
    scroll.moveClip(to: point)
  }
}
