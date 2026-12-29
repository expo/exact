import AppKit

// End on an unmodified click so the window test can count lost modified clicks.
struct Clicks {
  let origin: CGPoint
  private let buttons: [CGMouseButton] = [.left, .center, .right]
  private let types: [CGEventType] = [
    .leftMouseDown, .leftMouseUp, .otherMouseDown, .otherMouseUp, .rightMouseDown, .rightMouseUp,
  ]
  private let flags: [CGEventFlags] = [
    .maskShift, .maskControl, .maskAlternate, .maskCommand,
    [.maskShift, .maskControl, .maskAlternate, .maskCommand], [],
  ]

  func event(_ i: Int) -> CGEvent {
    let point = CGPoint(x: origin.x + Double(i / 2), y: origin.y)
    let event = CGEvent(
      mouseEventSource: nil, mouseType: types[i % 6], mouseCursorPosition: point,
      mouseButton: buttons[i % 6 / 2])!
    event.flags = flags[i % 36 / 6]
    return event
  }

  func check(_ e: GlobalPointerEvent, _ i: Int) {
    guard e.screenX == origin.x + Double(i / 2), e.screenY == origin.y else { exit(41) }
    precondition(e.kind == (i.isMultiple(of: 2) ? "down" : "up"))
    precondition(e.button == Double(i % 6 / 2))
    precondition(e.shiftKey == flags[i / 6].contains(.maskShift))
    precondition(e.ctrlKey == flags[i / 6].contains(.maskControl))
    precondition(e.altKey == flags[i / 6].contains(.maskAlternate))
    precondition(e.metaKey == flags[i / 6].contains(.maskCommand))
  }
}
