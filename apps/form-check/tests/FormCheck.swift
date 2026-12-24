import AppKit
import ExactAppModules
import LocalWebviewAutomation
import WebKit

import enum ExactModules.ModuleCallError

@main struct FormCheckTest {
  @MainActor static func main() async throws {
    _ = NSApplication.shared
    let base = CommandLine.arguments[1] + "/"
    var replies = [String]()
    var notices = [String]()
    let events = ExactNativeEvents(
      emit: { _, text in
        let event = try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
        let value = (event["args"] as! [String])[0]
        switch event["exact:event"] as! String {
        case "onreply": replies.append(value)
        case "onnotice": notices.append(value)
        default: fatalError("unexpected event")
        }
      }, onIntrinsicSize: { _ in })
    let provider = LocalWebviewAutomationProvider()
    let module = provider.init(context: ExactModuleContext())
    let factory = provider.views["check-page"]!
    let tab = try factory.create(module: module, props: ["src": base], events: events)
    let other = try factory.create(module: module, props: ["src": base], events: events)
    defer {
      other.destroy()
      module.destroy()
    }
    guard let page = tab.view as? WKWebView else {
      throw ModuleCallError.declaredRefusal(reason: "Missing browser host")
    }
    let sibling = other.view as! WKWebView
    for view in [page, sibling] {
      view.frame = NSRect(x: 0, y: 0, width: 480, height: 320)
    }
    func wait(_ label: String, _ condition: () -> Bool) async throws {
      let deadline = Date().addingTimeInterval(12)
      while !condition() {
        precondition(Date() < deadline, "Timeout waiting for \(label): \(replies) \(notices)")
        try await Task.sleep(for: .milliseconds(25))
      }
    }
    try await wait("load") {
      page.title == "Plant labels" && sibling.title == "Plant labels"
        && !page.isLoading && !sibling.isLoading
    }
    precondition(!page.configuration.websiteDataStore.isPersistent)
    let value = "Maple ' \" \\🌱"
    try tab.command("type", args: ["selector": "#name", "text": value])
    try await wait("type") { replies == ["Typed"] }
    try tab.command("click", args: ["selector": "#preview"])
    try await wait("click") { replies.last == "Clicked" && notices == ["Label updated"] }
    try tab.command("read", args: ["selector": "#result"])
    try await wait("read") { replies.last == "Plant · " + value }
    try other.command("read", args: ["selector": "#result"])
    try await wait("private sibling") { replies.last == "No label yet" }
    try tab.command("type", args: ["selector": "#preview", "text": "Wrong control"])
    try await wait("wrong control") { replies.last == "Unsupported target" }
    do {
      try tab.setProps(["src": "file:///refused"])
      fatalError("accepted a file URL")
    } catch ModuleCallError.invalidArgument {}
    do {
      try tab.command(
        "type", args: ["selector": "#name", "text": String(repeating: "é", count: 257)])
      fatalError("accepted a field value larger than 512 bytes")
    } catch ModuleCallError.invalidArgument {}
    do {
      try tab.command("read", args: ["selector": "body"])
      fatalError("accepted a non-ID selector")
    } catch ModuleCallError.invalidArgument {}
    _ = try await page.evaluateJavaScript(
      """
      window.postMessage("é".repeat(257), location.origin);
      window.postMessage({untyped: true}, location.origin);
      window.postMessage("End of notices", location.origin);
      """)
    try await wait("notice boundary") { notices.last == "End of notices" }
    precondition(notices == ["Label updated", "End of notices"])
    let count = replies.count
    try tab.command("read", args: ["selector": "#result"])
    tab.destroy()
    try other.command("read", args: ["selector": "#result"])
    try await wait("teardown") { replies.count > count }
    precondition(replies.count == count + 1 && replies.last == "No label yet")
    do {
      try tab.command("click", args: ["selector": "#preview"])
      fatalError("acted after destroy")
    } catch ModuleCallError.cancelled {}
  }
}
