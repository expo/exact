import AppKit
import ExactAppModules
import TipKit

@main
struct Check {
  @MainActor static func main() throws {
    _ = NSApplication.shared
    let store = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: store) }
    try FileManager.default.createDirectory(at: store, withIntermediateDirectories: true)
    try Tips.configure([.datastoreLocation(.url(store))])
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 300, height: 150),
      styleMask: [.titled], backing: .buffered, defer: false)
    var events: [String] = []
    var size = CGSize.zero
    let widget = InlineTip(
      events: ExactNativeEvents(
        emit: { _, value in events.append(value) }, onIntrinsicSize: { size = $0 }))
    window.contentView = widget.view
    window.orderFront(nil)
    func until(_ condition: () -> Bool) {
      let deadline = Date(timeIntervalSinceNow: 5)
      while !condition() {
        precondition(Date() < deadline)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
        widget.view.layoutSubtreeIfNeeded()
      }
    }
    for browse in [true, false] {
      let lesson = Lesson(id: browse ? "browse" : "close")
      size = .zero
      widget.update(.init(lesson: lesson.id))
      until { size.width == 300 && size.height > 1 }
      if browse {
        widget.browse(lesson)
        widget.browse(lesson)
      } else {
        lesson.invalidate(reason: .tipClosed)
      }
      until { !events.isEmpty }
      precondition(events.count == 1 && events[0].contains(browse ? "\"browse\"" : "\"dismissed\""))
      precondition(widget.view.subviews.isEmpty)
      events.removeAll()
      widget.destroy()
      widget.update(.init(lesson: lesson.id))
      until { !events.isEmpty }
      precondition(events.count == 1 && events[0].contains("\"dismissed\""))
      precondition(widget.view.subviews.isEmpty)
      events.removeAll()
    }
    widget.destroy()
  }
}
