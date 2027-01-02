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
    var sizes: [CGSize] = []
    let widget = InlineTip(
      events: ExactNativeEvents(
        emit: { _, value in events.append(value) }, onIntrinsicSize: { sizes.append($0) }))
    window.contentView = widget.view
    window.orderFront(nil)
    func until(_ condition: () -> Bool) {
      let deadline = Date(timeIntervalSinceNow: 5)
      while !condition() {
        precondition(Date() < deadline)
        _ = RunLoop.main.run(mode: .default, before: deadline)
        widget.view.layoutSubtreeIfNeeded()
      }
    }
    func lesson(_ id: String) -> Lesson {
      Lesson(
        id: id, heading: "Collection", detail: "Pick one", symbol: "star",
        primary: "Browse", secondary: "Later")
    }
    func show(_ tip: Lesson, done: Bool = false) {
      widget.update(
        .init(
          lesson: tip.id, heading: tip.heading, detail: tip.detail,
          symbol: tip.symbol, done: done, primary: tip.primary, secondary: tip.secondary))
    }
    show(lesson("complete"), done: true)
    precondition(sizes == [.zero])
    let slot = widget.view as! TipSlot
    slot.measured = nil
    show(lesson("complete"), done: true)
    show(lesson("complete"))
    precondition(slot.measured == nil)
    let add = lesson("add")
    show(add)
    until { sizes.last?.width == 300 }
    let original = widget.view.subviews.first!
    let count = sizes.count
    widget.update(
      .init(
        lesson: add.id, heading: "Updated", detail: nil, symbol: nil,
        done: false, primary: nil, secondary: nil))
    until { widget.view.subviews.first != nil && widget.view.subviews.first !== original }
    precondition(!sizes.dropFirst(count).contains(.zero))
    show(add, done: true)
    until { !add.shouldDisplay }
    precondition(events.isEmpty && sizes.last == .zero)
    for choice in ["primary", "secondary", "close"] {
      let tip = lesson(choice)
      sizes.removeAll()
      show(tip)
      until { sizes.last?.width == 300 && sizes.last!.height > 1 }
      let count = sizes.count
      widget.view.layout()
      precondition(sizes.count == count)
      window.setContentSize(NSSize(width: 220, height: 150))
      until { sizes.last?.width == 220 }
      precondition(widget.view.subviews.first?.frame.width == 220)
      if choice != "close" {
        widget.choose(choice, for: tip)
        widget.choose(choice, for: tip)
      } else {
        tip.invalidate(reason: .tipClosed)
      }
      until { !events.isEmpty }
      let event = choice == "close" ? "dismissed" : "choose" + choice.capitalized
      precondition(events.count == 1 && events[0].contains(event))
      precondition(widget.view.subviews.isEmpty && sizes.last == .zero)
      show(tip)
      precondition(slot.measured == nil)
      window.setContentSize(NSSize(width: 300, height: 150))
      events.removeAll()
      widget.destroy()
      show(tip)
      until { !events.isEmpty }
      precondition(events.count == 1 && events[0].contains("\"dismissed\""))
      precondition(widget.view.subviews.isEmpty)
      events.removeAll()
    }
    widget.destroy()
  }
}
