import UIKit

@MainActor func readsOpeningDisplay(_ view: SessionView) -> Bool { view.tag == 0 }
func pumpAppTransport(_ view: SessionView) {}
func pumpIbexCarrier(_ view: SessionView) -> Bool { false }
func attachNativeDestination(
  _: SessionView, _: UnsafeMutableRawPointer, opening: Bool = false
) {}

@MainActor func openAppSession(
  _ view: SessionView, _ session: UnsafeMutableRawPointer, _ location: String, launching: Bool
) -> Bool {
  precondition(launching && !view.viewportCover)
  precondition(probe_sample_calls() == 1, "session opened before the viewport report")
  if #available(iOS 26, *) {
    precondition(probe_last_sample().preferences == 1 << 28)
  } else {
    precondition(probe_last_sample().preferences == 0)
  }
  return true
}

@main
@MainActor
struct GlassOpening {
  static func main() {
    probe_contain()
    let plain = SessionView(frame: .zero)
    plain.tag = 1
    precondition(!plain.samplesBeforeOpen, "a linked reader changed the plain launch")
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
    let screen = ScreenController()
    window.rootViewController = screen
    screen.view.frame = window.bounds
    window.addSubview(screen.view)
    screen.view.setNeedsLayout()
    screen.view.layoutIfNeeded()
    let view = screen.sessions.first!
    precondition(view.refusals.isEmpty, view.refusals.joined())
    precondition(view.takes == 1, "expected one presentation, got \(view.takes)")
    print("Glass opening passed")
  }
}
