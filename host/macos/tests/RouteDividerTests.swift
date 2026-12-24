import AppKit

let macRouteDividers: [UInt32: (CGFloat, CGFloat, CGFloat)] = [1: (440, 390, 610)]

struct Snapshot {
  struct Entry { var outlet = 0, modal_group = 0, column = 0, node: UInt32 = 1, route: UInt32 = 1 }
  var entries = [Entry(), Entry(column: 1, node: 2, route: 2)]
  var visible: Set<UInt32> = [1, 2]
  func inert(_ node: UInt32) -> Bool { false }
}

@MainActor func macSetSplitWidth(_ host: SessionView, _ route: UInt32, _ width: UInt32) -> Int32 {
  precondition(route == 1)
  host.views[1]?.setFrameSize(NSSize(width: Int(width), height: 16))
  return 1
}

final class SessionView: NSView {
  var session: SessionView? { self }
  var routeRoots = Snapshot()
  let views: [UInt32: NSView] = [1: NSView()]
  let article = NSTextField(wrappingLabelWithString: String(repeating: "An article. ", count: 60))

  func take() {
    let x = views[1]!.frame.width
    let width = bounds.width - x
    let size = article.sizeThatFits(NSSize(width: width, height: 600))
    article.frame = NSRect(x: x, y: 0, width: width, height: size.height)
    syncMacRouteDividers(self, routeRoots)
  }
}

@main
struct RouteDividerTests {
  @MainActor static func main() {
    _ = NSApplication.shared
    let frame = NSRect(x: 0, y: 0, width: 1200, height: 600)
    let window = NSWindow(contentRect: frame, styleMask: .titled, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    defer { window.close() }
    let host = SessionView(frame: frame)
    window.contentView = host
    host.addSubview(host.views[1]!)
    host.addSubview(host.article)
    _ = macSetSplitWidth(host, 1, 440)
    host.take()
    guard let divider = host.hitTest(NSPoint(x: 440, y: 200)) as? MacDividers else {
      preconditionFailure("The divider must reach below the library link")
    }
    func mouse(_ type: NSEvent.EventType, _ x: CGFloat, clicks: Int = 1) {
      let event = NSEvent.mouseEvent(
        with: type, location: NSPoint(x: x, y: 200),
        modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil,
        eventNumber: 1, clickCount: clicks, pressure: 1)!
      switch type {
      case .leftMouseDown:
        precondition(host.hitTest(event.locationInWindow) === divider)
        divider.mouseDown(with: event)
      case .leftMouseDragged: divider.mouseDragged(with: event)
      default: divider.mouseUp(with: event)
      }
    }
    func check(_ width: CGFloat) {
      precondition(
        divider.frame.midX == width && host.article.frame.width == 1200 - width,
        "expected \(width) got \(divider.frame) \(host.article.frame)")
      precondition(divider.accessibilityValue() as? CGFloat == width)
    }
    precondition(divider.accessibilityRole() == .splitter)
    precondition(macRouteDividerCursor(divider) === NSCursor.resizeLeftRight)
    precondition(macRouteDividerCursor(host.article) == nil)
    precondition(divider.accessibilityMinValue() as? CGFloat == 390)
    precondition(divider.accessibilityMaxValue() as? CGFloat == 610)
    check(440)
    mouse(.leftMouseDown, 440)
    mouse(.leftMouseDragged, 200)
    check(390)
    let wide = host.article.frame.height
    mouse(.leftMouseDragged, 900)
    check(610)
    precondition(host.article.frame.height > wide)
    mouse(.leftMouseUp, 900)
    precondition(window.firstResponder === divider)
    for code: UInt16 in [123, 124] {
      let event = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: [],
        timestamp: 1, windowNumber: window.windowNumber, context: nil, characters: "",
        charactersIgnoringModifiers: "", isARepeat: false, keyCode: code)!
      window.firstResponder?.keyDown(with: event)
      check(code == 123 ? 594 : 610)
    }
    mouse(.leftMouseDown, 610, clicks: 2)
    check(440)
    host.routeRoots.entries[0].route = 2
    host.take()
    precondition(divider.superview == nil)
  }
}
