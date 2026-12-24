import AppKit

final class MacControlLabel: SceneBoxView {
  override func hitTest(_ point: NSPoint) -> NSView? {
    if let hit = super.hitTest(point) { return hit }
    guard !isHidden, !isInert, !isDisabled, !pointerEventsNone,
      bounds.contains(convert(point, from: superview))
    else { return nil }
    return self
  }

  override func mouseUp(with event: NSEvent) {
    guard bounds.contains(convert(event.locationInWindow, from: nil)) else { return }
    var pending = subviews
    while let child = pending.popLast() {
      if child.isHidden { continue }
      if let form = child as? MacFormView {
        if form.control.isEnabled { form.control.performClick(nil) }
        return
      }
      if child is NSTextField || child is NSTextView {
        window?.makeFirstResponder(child)
        return
      }
      pending += child.subviews
    }
  }
}
