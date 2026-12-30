import UIKit

func pumpAppTransport(_ view: SessionView) {}
func pumpIbexCarrier(_ view: SessionView) -> Bool { false }

@MainActor func openAppSession(
  _ view: SessionView, _ session: UnsafeMutableRawPointer, _ location: String, launching: Bool
) -> Bool {
  precondition(launching && !view.viewportCover)
  if #available(iOS 26, *) {
    precondition(probe_sample_calls() == 1, "session opened before the viewport report")
    precondition(probe_last_sample().preferences == 1 << 28)
  }
  return true
}

@main
@MainActor
struct GlassOpening {
  static func main() {
    probe_contain()
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
    let screen = ScreenController()
    window.rootViewController = screen
    screen.openSessions(in: window.bounds)
    let view = screen.sessions.first!
    precondition(view.takes == 1 && view.refusals.isEmpty)
    print("Glass opening passed")
  }
}
