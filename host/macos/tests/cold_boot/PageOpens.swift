// Opens pages in a hidden window through `ProtocolOpens.swift`, with an engine that answers on call.
import AppKit

let macosHasMultiWindow = CommandLine.arguments.contains("--windows")
final class ExactWindow: NSWindow { var shows = 0 }
@MainActor func showMacWindow(_ window: ExactWindow) { window.shows += 1 }
@MainActor func protocolEpoch(_ view: SessionView) -> UInt64 { 0 }

@MainActor final class SessionView {
  let opens = AppProtocolOpens()
  let window: NSWindow? = ExactWindow()
  let firstFrameTime: Double? = 0
  let session: Int? = 1
  let retired = false
  var refusals = 0
  var shows: Int { (window as! ExactWindow).shows }
  func take() { opens.finish(self) }
  func sessionError() -> String { "" }
  func presentRefusal(_: String) { refusals += 1 }
}

extension AppProtocolOpens {
  /// "later" is answered by another thread, as a worker engine answers.
  func send(_ session: Int, _ url: String) -> Bool {
    if url == "/later" { waiting = 7 } else { accepted = url == "/room" }
    return true
  }
  func answer(_ view: SessionView, _ accepted: Bool) {
    (waiting, self.accepted) = (0, accepted)
    finish(view)
  }
}

@main @MainActor struct Checks {
  static func main() {
    let refusedShows = macosHasMultiWindow ? 0 : 1
    func open(_ route: String) -> SessionView {
      let view = SessionView()
      view.opens.receive(route, view, 0)
      return view
    }
    precondition(open("/room").shows == 1)
    let refused = open("/missing")
    precondition(refused.refusals == 1 && refused.shows == refusedShows)
    for accepted in [true, false] {
      let view = open("/later")
      view.take()
      precondition(view.shows == 0, "the window appeared before its page")
      view.opens.answer(view, accepted)
      precondition(view.shows == (accepted ? 1 : refusedShows), "accepted: \(accepted)")
      view.take()
      precondition(view.shows <= 1, "a later update showed the window again")
    }
  }
}
