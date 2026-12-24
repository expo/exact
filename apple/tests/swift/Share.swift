import Foundation

let shareGroup = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
  .absoluteString
let sharePrefix = "/share?text="

@MainActor final class Scene {
  enum State { case foregroundActive, background }
  var activationState = State.foregroundActive
}
@MainActor final class Window { let windowScene: Scene? = Scene() }
@MainActor final class ScreenController { var soleSession: SessionView? }
@MainActor final class SessionView {
  let window: Window? = Window()
  var session: Int? = 1
  var failure: String?
  var opened: [String] = []
  var refuse = false
  func open(_ url: String) {
    if refuse { failure = "refused" } else { opened.append(url) }
  }
}

@main struct ShareTest {
  @MainActor static func main() async throws {
    let inbox = try ShareInbox.shared(shareGroup)
    func refuses(_ text: String, _ code: CocoaError.Code) throws {
      do {
        try inbox.save(text)
        fatalError("unexpected acceptance")
      } catch let error as CocoaError where error.code == code {}
    }
    let full = String(repeating: "é", count: 32768)
    try refuses("", .fileReadTooLarge)
    try refuses(full + "x", .fileReadTooLarge)
    try Data([0xff]).write(to: inbox.directory.appendingPathComponent("0.txt"))
    try Data(repeating: 65, count: 65537).write(
      to: inbox.directory.appendingPathComponent("0a.txt"))
    try Data("a+b".utf8).write(to: inbox.directory.appendingPathComponent("0b.txt"))
    try inbox.save(full)
    for i in 3...30 {
      try Data("next".utf8).write(to: inbox.directory.appendingPathComponent("z\(i).txt"))
    }
    try refuses("too many", .fileWriteOutOfSpace)
    let receiver = shareReceiver(ScreenController.self)
    let screen = ScreenController()
    let session = SessionView()
    precondition(receiver.receive(screen, foreground: true) == nil)
    screen.soleSession = session
    await receiver.receive(screen, foreground: false)?.value
    precondition(session.opened == ["/share?text=a%2Bb"])
    precondition(receiver.receive(screen, foreground: false) == nil)
    session.failure = "refused"
    await receiver.receive(screen, foreground: true)?.value
    precondition(session.opened.count == 1)
    session.failure = nil
    session.refuse = true
    await receiver.receive(screen, foreground: true)?.value
    precondition(session.failure != nil)
    var count = try inbox.pending().count
    precondition(count == 29)
    try await inbox.deliver { text in text == full }
    count = try inbox.pending().count
    precondition(count == 28)
    precondition(ShareInbox.text(NSAttributedString(string: "abc")) == "abc")
    precondition(ShareInbox.text(Data([0xff]) as NSData) == nil)
    precondition(ShareInbox.text(inbox.directory as NSURL) == nil)
  }
}
