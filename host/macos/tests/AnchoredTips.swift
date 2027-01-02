import AppKit

final class SessionView: NSView {
  var views: [UInt32: NSView] = [:]
}

@MainActor func macToolbarAnchor(
  _ toolbar: NSToolbar?, _ id: UInt32?, requireEnabled: Bool
) -> NSToolbarItem? { nil }

struct Snapshot {
  let raw: [String]
}

func exact_snapshot_visit_tips(
  _ rows: [String], _ context: UnsafeMutableRawPointer,
  _ visit: @convention(c) (UnsafeMutableRawPointer?, UInt32, UnsafePointer<UInt8>?, Int) -> Void
) {
  for (index, row) in rows.enumerated() {
    Array(row.utf8).withUnsafeBufferPointer {
      visit(context, UInt32(index), $0.baseAddress, $0.count)
    }
  }
}

extension TipPresenter {
  fileprivate var firstLesson: AnchorLesson? { offers[0] }
  fileprivate var stopped: Bool { watchers.isEmpty && panel == nil && watched.isEmpty }
  fileprivate var visible: UInt32? { panel?.isShown == true ? showing : nil }
  fileprivate func closeFirst() {
    panel?.animates = false
    panel?.close()
  }
}

@main
struct CheckAnchors {
  @MainActor static func main() throws {
    _ = NSApplication.shared
    let store = URL(fileURLWithPath: CommandLine.arguments[1])
    try Tips.configure([.datastoreLocation(.url(store))])
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 400, height: 250),
      styleMask: [.titled], backing: .buffered, defer: false)
    let host = SessionView(frame: window.contentLayoutRect)
    for node: UInt32 in [0, 1] {
      let button = NSButton(title: "Explore", target: nil, action: nil)
      button.frame = NSRect(x: 100, y: 60 + 70 * Int(node), width: 150, height: 45)
      host.addSubview(button)
      host.views[node] = button
    }
    func until(_ label: String, _ condition: () -> Bool) {
      let end = Date(timeIntervalSinceNow: 5)
      while !condition() {
        precondition(Date() < end, label)
        _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
      }
    }
    var presenter = TipPresenter.attached(to: host)
    let first = "06:browse7:Brow\0se7:Sourcesstar"
    let second = "04:read4:Read7:Articlebook"
    let lesson = AnchorLesson(id: "read", heading: "Read", detail: "Article", symbol: "book")
    syncTips(host, Snapshot(raw: [first]))
    until("eligibility") { presenter.firstLesson?.shouldDisplay == true }
    let browse = presenter.firstLesson!
    precondition(browse.heading == "Brow\0se")
    window.contentView = host
    window.orderFront(nil)
    until("window attachment") { presenter.visible == 0 }
    syncTips(host, Snapshot(raw: [first, second]))
    until("second offer") { lesson.shouldDisplay }
    let secondButton = host.views[1]!
    let frame = secondButton.frame
    secondButton.frame = .zero
    presenter.closeFirst()
    until("transient close") { presenter.visible == nil }
    syncTips(host, Snapshot(raw: [first, second]))
    precondition(browse.shouldDisplay && presenter.visible == nil)
    closeTips(host)
    precondition(presenter.stopped)
    presenter = TipPresenter.attached(to: host)
    syncTips(host, Snapshot(raw: ["", second]))
    secondButton.frame = frame
    until("next offer") { presenter.visible == 1 }
    closeTips(host)
    precondition(presenter.stopped && lesson.shouldDisplay)
    presenter = TipPresenter.attached(to: host)
    syncTips(host, Snapshot(raw: ["", "1" + second.dropFirst()]))
    until("completion") {
      if case .invalidated = lesson.status { return presenter.visible == nil }
      return false
    }
    syncTips(host, Snapshot(raw: ["", second]))
    precondition(!lesson.shouldDisplay && presenter.visible == nil)
  }
}
