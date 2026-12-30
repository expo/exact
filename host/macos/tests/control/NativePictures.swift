import AppKit
import WebKit

@MainActor final class SessionView: NSView {
  var views: [Int: NSView] = [:]
  var retired = false
  var dialog: NSPanel?
  var snapshotContent: NSView { dialog?.contentView ?? self }
  func captureSnapshotPNG(to: URL, complete: Bool) throws -> Bool { true }
}

@MainActor final class SceneNativeViewContainer: NSView {
  var nonce = 0
  var shown = true
  var instance: Provider? = Provider()
}

@MainActor final class Provider {
  var reply: (@MainActor (NSImage?) -> Void)?
  var synchronous = false
  var inSnapshot = false

  func snapshot(_ done: @escaping @MainActor (NSImage?) -> Void) {
    inSnapshot = true
    defer { inSnapshot = false }
    reply = done
    if synchronous { done(nil) }
  }
}

// CAPTURE

@MainActor final class ExactNativeEvents {
  func intrinsicSize(_ size: CGSize) {}
}

// NOTE

extension MacNativePictures {
  fileprivate var deadline: Timer? { timer }
}

extension NotePage {
  func checkReplacement() {
    let events = ExactNativeEvents()
    var replies = 0
    func queue() {
      picture { image in
        precondition(image == nil)
        replies += 1
      }
    }
    show("first", events: events)
    queue()
    precondition(replies == 0)
    show("second", events: events)
    precondition(replies == 1)
    queue()
    precondition(replies == 1)
    close()
    precondition(replies == 2 && waiting.isEmpty)
  }

  func checkFailure(provisional: Bool) {
    let events = ExactNativeEvents()
    show("note", events: events)
    var replies = 0
    picture { image in
      precondition(image == nil)
      replies += 1
    }
    precondition(replies == 0)
    let error = URLError(.cancelled)
    let delegate: WKNavigationDelegate = self
    if provisional {
      delegate.webView?(self, didFailProvisionalNavigation: navigation, withError: error)
    } else {
      delegate.webView?(self, didFail: navigation, withError: error)
    }
    precondition(replies == 1 && waiting.isEmpty, "failed navigation")
  }
}

@main struct Check {
  @MainActor static func main() {
    _ = NSApplication.shared
    let host = SessionView(frame: NSRect(x: 0, y: 0, width: 600, height: 100))
    let window = NSWindow(
      contentRect: host.bounds, styleMask: .borderless, backing: .buffered, defer: false)
    window.contentView = host
    let slots = (0..<7).map { i in
      let view = SceneNativeViewContainer(frame: NSRect(x: i * 80, y: 0, width: 80, height: 80))
      host.addSubview(view)
      host.views[i] = view
      return view
    }
    let picture = NSImage(size: slots[0].bounds.size)
    let url = URL(fileURLWithPath: "result.png")
    let provider = slots[0].instance!
    host.views = [0: slots[0]]
    provider.synchronous = true
    var draws = 0
    host.withNativePictures(for: url) {
      precondition(!provider.inSnapshot, "reentrant draw")
      draws += 1
    }
    precondition(draws == 1)
    provider.synchronous = false

    for retire in [false, true] {
      host.withNativePictures(for: url) {
        precondition(slots[0].subviews.isEmpty, "stale content")
        draws += 1
      }
      if retire {
        host.retired = true
      } else {
        host.dialog = NSPanel(
          contentRect: host.bounds, styleMask: .titled, backing: .buffered, defer: false)
        precondition(host.snapshotContent !== host)
      }
      provider.reply!(picture)
      host.dialog = nil
    }
    precondition(draws == 3)
    host.retired = false

    weak var finished: MacNativePictures?
    weak var timer: Timer?
    do {
      let batch = MacNativePictures(host, host) { draws += 1 }
      finished = batch
      batch.capture([slots[0]])
      timer = batch.deadline
      precondition(timer?.isValid == true)
    }
    provider.reply!(nil)
    precondition(timer?.isValid != true)
    precondition(draws == 4 && finished == nil, "completed capture retained")

    let page = NotePage()
    page.checkReplacement()
    page.checkFailure(provisional: true)
    page.checkFailure(provisional: false)

    func counts() -> [Int] { slots.map { $0.subviews.count } }
    let batch = MacNativePictures(host, host) {
      precondition(counts() == [1, 0, 0, 0, 0, 0, 0], "stale or extra picture")
      draws += 1
    }
    let earliest = Date().addingTimeInterval(2)
    batch.capture(slots)
    let deadline = batch.deadline!
    precondition(deadline.fireDate >= earliest && deadline.fireDate <= Date().addingTimeInterval(2))
    let replies = slots.map { $0.instance!.reply! }
    replies[0](picture)
    replies[0](picture)
    replies[1](nil)
    replies[2](picture)
    slots[2].nonce += 1
    slots[3].setFrameSize(NSSize(width: 30, height: 30))
    replies[3](picture)
    slots[4].removeFromSuperview()
    replies[4](picture)
    precondition(draws == 4 && counts().allSatisfy { $0 == 0 })
    deadline.fireDate = Date()
    let limit = Date().addingTimeInterval(5)
    while draws == 4 && Date() < limit {
      RunLoop.main.run(mode: .default, before: limit)
    }
    precondition(draws == 5 && !deadline.isValid)
    weak var late: NSImage?
    autoreleasepool {
      let image = NSImage(size: picture.size)
      late = image
      replies[5](image)
      replies[6](image)
    }
    precondition(late == nil, "retained late reply")
    precondition(draws == 5 && counts().allSatisfy { $0 == 0 }, "late reply or leaked overlay")
  }
}
