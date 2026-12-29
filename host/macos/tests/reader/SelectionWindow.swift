import WebKit

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let host = sessionView, let window, macCoreOffMain == expectsWorker else {
      fatalError("wrong session")
    }
    func node(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String? { node(name).flatMap { host.snapshot?.text($0) } }
    func until(_ step: String, _ ready: () -> Bool) {
      let end = Date().addingTimeInterval(20)
      while !ready() {
        if Date() > end { fatalError("\(step), marked \(text("marked") ?? "-")") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func select(_ web: WKWebView, _ index: Int) -> NSPoint {
      var point: NSPoint?
      web.evaluateJavaScript(
        """
        var r = document.createRange();
        r.selectNodeContents(document.querySelectorAll("p")[\(index)]);
        getSelection().removeAllRanges();
        getSelection().addRange(r);
        r.getBoundingClientRect().toJSON()
        """, in: nil, in: .defaultClient
      ) { result in
        let box = (try! result.get()) as! [String: Double]
        point = web.convert(NSPoint(x: box["left"]! + 5, y: box["top"]! + 5), to: nil)
      }
      until("selection") { point != nil }
      return point!
    }
    func menu(_ web: WKWebView) -> NSMenuItem {
      let point = select(web, 0)
      @MainActor final class Capture {
        var mark: NSMenuItem?
      }
      let captured = Capture()
      let center = NotificationCenter.default
      let token = center.addObserver(
        forName: NSMenu.didBeginTrackingNotification, object: nil, queue: .main
      ) { note in
        MainActor.assumeIsolated {
          let menu = note.object as! NSMenu
          // AppKit asks the view to update the menu after this notification.
          CFRunLoopPerformBlock(CFRunLoopGetMain(), RunLoop.Mode.eventTracking.rawValue as CFString)
          {
            defer { menu.cancelTracking() }
            let items = menu.items
            guard
              let lookup = items.firstIndex(where: {
                $0.identifier?.rawValue == "WKMenuItemIdentifierLookUp"
              }),
              items[lookup].isEnabled, lookup + 2 < items.count,
              items.contains(where: {
                $0.identifier?.rawValue == "WKMenuItemIdentifierCopy" && $0.isEnabled
              }),
              items[lookup + 1].title == "Mark Read", items[lookup + 1].isEnabled,
              items[lookup + 2].title == "Save", !items[lookup + 2].isEnabled
            else { fatalError("reader menu \(items)") }
            captured.mark = items[lookup + 1]
          }
        }
      }
      defer { center.removeObserver(token) }
      web.rightMouseDown(
        with: NSEvent.mouseEvent(
          with: .rightMouseDown, location: point, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!)
      until("reader menu") { captured.mark != nil }
      return captured.mark!
    }
    func choose(_ item: NSMenuItem) {
      precondition(NSApp.sendAction(item.action!, to: item.target, from: item))
    }
    until("chapter") { text("loads") == "1" }
    let reader = host.views[node("chapter")!] as! ExactWebViewReader
    let old = reader.content!
    precondition(!old.configuration.defaultWebpagePreferences.allowsContentJavaScript)
    precondition(old.uiDelegate == nil)
    let button = host.snapshot!.node(node("mark")!)!
    precondition(button.width == 0 && button.height == 0)
    let mark = menu(old)
    _ = select(old, 1)
    choose(mark)
    until("second occurrence") { text("marked") == "7-14: あの本を読む。" }
    precondition(text("lines") == "1")
    precondition(host.performAccessiblePress(node("next")!))
    until("replacement") { text("loads") == "2" }
    let web = reader.content!
    let next = menu(web)
    precondition(!(mark.target as! NSMenuItemValidation).validateMenuItem(mark))
    choose(mark)
    choose(next)
    until("after ruby") { text("marked") == "5-12: あの本を読む。" }
    _ = select(web, 1)
    choose(next)
    until("two columns") { text("marked") == "12-19: あの本を読む。" && text("lines") == "2" }
  }
}
