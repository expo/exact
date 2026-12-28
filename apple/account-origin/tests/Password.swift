import AppKit

final class SessionView: NSView {}
enum AccountOriginHost {
  typealias SheetDone = (Int32, String?) -> Void
}

@main struct Check {
  @MainActor static func main() {
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 400, height: 300),
      styleMask: [.titled], backing: .buffered, defer: false)
    let view = SessionView()
    window.contentView = view
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    var answers: [(Int32, String?)] = []
    func open() -> NSWindow {
      accountOriginAuthorize(view, "https://login.example:8443/token", "") {
        answers.append(($0, $1))
      }
      return window.attachedSheet!
    }
    func descendants(_ view: NSView) -> [NSView] {
      [view] + view.subviews.flatMap(descendants)
    }
    let sheet = open()
    let fields = descendants(sheet.contentView!).compactMap { $0 as? NSTextField }
    precondition(fields.contains { $0.stringValue.contains("login.example:8443") })
    let user = fields.first { $0.placeholderString == "User name" }!
    let password = fields.compactMap { $0 as? NSSecureTextField }.first!
    user.stringValue = "person"
    password.stringValue = "sample"
    window.endSheet(sheet, returnCode: .alertFirstButtonReturn)
    let deadline = Date().addingTimeInterval(15)
    while answers.isEmpty && Date() < deadline {
      RunLoop.main.run(mode: .default, before: deadline)
    }
    precondition(answers.count == 1 && answers[0].0 == 0 && answers[0].1 == "person\0sample")
    precondition(password.stringValue.isEmpty && user.stringValue.isEmpty)
    _ = open()
    closeAuthHost(view)
    precondition(answers.count == 2 && answers[1].0 == 1 && answers[1].1 == nil)
  }
}
