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
  let view = NSView()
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

// Control when WebKit hands back the picture, including during didFinish.
private class SnapshotWebView: WKWebView {
  var completion: (@MainActor (NSImage?, Error?) -> Void)?
  var immediate = false

  override func takeSnapshot(
    with configuration: WKSnapshotConfiguration?,
    completionHandler: @escaping @MainActor (NSImage?, Error?) -> Void
  ) {
    if immediate {
      completionHandler(nil, nil)
    } else {
      completion = completionHandler
    }
  }
}

// NOTE

extension MacNativePictures {
  fileprivate var deadline: Timer? { timer }
}

extension NotePage {
  func checkSnapshotReplies() {
    let events = ExactNativeEvents()
    show("first", events: events)
    immediate = true
    var replies = 0
    picture { _ in
      replies += 1
      if replies == 1 { self.show("second", events: events) }
    }
    var secondReplies = 0
    picture { image in
      precondition(image == nil)
      secondReplies += 1
    }
    webView(self, didFinish: navigation)
    precondition(replies == 1, "reentrant reload answered twice")
    precondition(secondReplies == 1 && waiting.isEmpty, "reply moved to the next document")

    immediate = false
    picture { image in
      precondition(image == nil, "picture of replaced page")
      replies += 1
    }
    webView(self, didFinish: navigation)
    show("third", events: events)
    completion!(NSImage(size: NSSize(width: 1, height: 1)), nil)
    completion = nil
    precondition(replies == 2)
    close()
  }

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
    slots[1].shown = false
    slots[2].clipsToBounds = true
    slots[2].setFrameSize(.zero)
    slots[3].instance = nil
    host.views = [0: slots[0], 1: slots[1], 2: slots[2], 3: slots[3]]
    provider.synchronous = true
    var draws = 0
    host.withNativePictures(for: url) {
      precondition(!provider.inSnapshot, "reentrant draw")
      draws += 1
    }
    precondition(draws == 1 && slots[1].instance!.reply == nil && slots[2].instance!.reply == nil)
    host.views = [0: slots[0]]
    slots[1].shown = true
    slots[2].setFrameSize(picture.size)
    slots[3].instance = Provider()
    for slot in slots {
      let child = slot.instance!.view
      child.frame = slot.bounds
      slot.addSubview(child)
    }
    provider.synchronous = false

    for retire in [false, true] {
      host.withNativePictures(for: url) {
        precondition(slots[0].subviews == [provider.view], "stale content")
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
    page.checkSnapshotReplies()
    page.checkReplacement()
    page.checkFailure(provisional: true)
    page.checkFailure(provisional: false)

    let child = provider.view
    child.wantsLayer = true
    child.layer!.backgroundColor = NSColor.red.cgColor
    let clear = NSImage(size: child.bounds.size, flipped: false) { _ in true }
    func red() -> CGFloat {
      let slot = slots[0]
      slot.displayIfNeeded()
      let bitmap = slot.bitmapImageRepForCachingDisplay(in: slot.bounds)!
      slot.cacheDisplay(in: slot.bounds, to: bitmap)
      return bitmap.colorAt(x: 20, y: 20)!.usingColorSpace(.deviceRGB)!.redComponent
    }
    precondition(red() > 0.9)
    var drewClear = false
    host.withNativePictures(for: url) {
      drewClear = true
      precondition(red() < 0.1, "live child under transparent picture")
    }
    provider.reply!(clear)
    precondition(drewClear && red() > 0.9, "child not restored")

    func counts() -> [Int] { slots.map { $0.subviews.filter { $0 is NSImageView }.count } }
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
