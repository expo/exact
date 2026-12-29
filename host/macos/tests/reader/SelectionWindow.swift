import WebKit

let fixtureActive = true
let exportFolder = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
@MainActor func fixturePanel() -> NSSavePanel { NSSavePanel() }

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    startIfNeeded()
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
    func click(_ web: WKWebView, _ point: NSPoint) -> NSEvent {
      NSEvent.mouseEvent(
        with: .rightMouseDown, location: point, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: web.window!.windowNumber,
        context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
    }
    func menu(_ web: WKWebView, link: Bool = false) -> [NSMenuItem] {
      let event = click(web, select(web, 0))
      @MainActor final class Capture {
        var commands: [NSMenuItem]?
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
            let timer = Timer(timeInterval: 10, repeats: false) { _ in fatalError("WebKit menu") }
            RunLoop.main.add(timer, forMode: .eventTracking)
            // Let WebKit answer any selection query from willOpenMenu first.
            web.evaluateJavaScript("0", in: nil, in: .defaultClient) { _ in
              defer {
                timer.invalidate()
                menu.cancelTracking()
              }
              let items = menu.items
              let identifiers = items.map { $0.identifier?.rawValue }
              let actions = items.filter { $0.target is ReaderMenuAction }
              guard let first = actions.first, let index = items.firstIndex(of: first)
              else { fatalError("missing reader actions \(items)") }
              let lookup = identifiers.firstIndex(of: "WKMenuItemIdentifierLookUp")
              let copy = identifiers.firstIndex(of: "WKMenuItemIdentifierCopy")
              if let lookup {
                precondition(items[lookup].isEnabled && index == lookup + 1)
              } else {
                let anchor = copy ?? identifiers.firstIndex(of: "WKMenuItemIdentifierCopyLink")
                precondition(anchor == index + actions.count)
              }
              if let copy { precondition(items[copy].isEnabled) }
              if web.window === window {
                if link {
                  precondition(identifiers.contains("WKMenuItemIdentifierCopyLink"))
                } else {
                  precondition(lookup != nil && copy != nil)
                }
              }
              captured.commands = actions
            }
          }
        }
      }
      defer { center.removeObserver(token) }
      web.rightMouseDown(with: event)
      until("reader menu") { captured.commands != nil }
      return captured.commands!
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
    let commands = menu(old, link: true)
    precondition(commands.map(\.title) == ["Mark Read", "Save", "Export"])
    precondition(commands.map(\.isEnabled) == [true, false, true])
    let mark = commands[0]
    guard mark.state == .on, commands[1].state == .off else { fatalError("selection checkmark") }
    let fallback = NSMenu()
    let copy = fallback.addItem(withTitle: "Copy", action: nil, keyEquivalent: "")
    copy.identifier = NSUserInterfaceItemIdentifier("WKMenuItemIdentifierCopy")
    old.willOpenMenu(fallback, with: click(old, .zero))
    guard fallback.items.map(\.title) == ["Mark Read", "Save", "Export", "Copy"]
    else { fatalError("selection order without Look Up") }
    _ = select(old, 1)
    choose(mark)
    until("second occurrence") { text("marked") == "7-14: あの本を読む。" }
    precondition(text("lines") == "1")
    // Resigning between the press and WebKit's reply must invalidate only the export.
    host.isWindowKey = true
    choose(commands[2])
    NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
    NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: window)
    until("export action") { text("marked") == "あの本を読む。" }
    precondition(window.attachedSheet == nil)
    choose(commands[2])
    until("export panel") { (window.attachedSheet as? NSSavePanel)?.isVisible == true }
    let panel = window.attachedSheet as! NSSavePanel
    precondition(
      panel.nameFieldStringValue == "Reading.txt" && panel.identifier?.rawValue == "passage")
    panel.cancel(nil)
    until("cancel export") { window.attachedSheet == nil }
    precondition(host.performAccessiblePress(node("next")!))
    until("replacement") { text("loads") == "2" }
    let web = reader.content!
    let next = menu(web)[0]
    precondition(!(mark.target as! NSMenuItemValidation).validateMenuItem(mark))
    choose(mark)
    choose(next)
    until("after ruby") { text("marked") == "5-12: あの本を読む。" }
    _ = select(web, 1)
    choose(next)
    until("two columns") { text("marked") == "12-19: あの本を読む。" && text("lines") == "2" }

    func checkPresentation(_ button: String, _ frame: String, _ expected: String) {
      precondition(host.performAccessiblePress(node(button)!))
      var page: WKWebView?
      until(frame) {
        guard let id = node(frame), let web = (host.views[id] as? ExactWebViewReader)?.content,
          let presented = web.window, presented !== window,
          web.url != nil, !web.isLoading
        else { return false }
        page = web
        return true
      }
      let actions = menu(page!)
      precondition(actions.map(\.title) == ["Mark Read"])
      choose(actions[0])
      until(expected) { text("marked") == expected }
    }
    checkPresentation("open", "sample", "0-10: In a sheet")
    checkPresentation("previewButton", "note", "0-7: Preview")
  }
}
