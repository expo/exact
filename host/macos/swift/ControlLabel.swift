import AppKit

final class MacControlLabel: SceneBoxView {
  private var pressed = false

  override func hitTest(_ point: NSPoint) -> NSView? {
    if let hit = super.hitTest(point) { return hit }
    guard !isHidden, !isInert, !isDisabled, !pointerEventsNone,
      bounds.contains(convert(point, from: superview))
    else { return nil }
    return self
  }

  override func mouseDown(with event: NSEvent) {
    pressed = acceptsPointerPress(at: event.locationInWindow)
  }

  override func mouseUp(with event: NSEvent) {
    let beganHere = pressed
    pressed = false
    guard beganHere, acceptsPointerPress(at: event.locationInWindow) else { return }
    var pending = subviews
    while let child = pending.popLast() {
      if child.isHidden { continue }
      if let form = child as? MacFormView {
        if form.control.isEnabled { form.control.performClick(nil) }
        return
      }
      if let field = child as? NSControl, field is NSDatePicker || field is NSTextField {
        if field.isEnabled { window?.makeFirstResponder(field) }
        return
      }
      if let editor = child as? NSTextView, editor.isEditable {
        window?.makeFirstResponder(editor)
        return
      }
      pending += child.subviews
    }
  }
}
