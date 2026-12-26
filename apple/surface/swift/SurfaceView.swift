import Foundation

/// The view of each canvas in an app with `surfaces` (LLP 1009). It passes the canvas's
/// arguments in, and raises what the surface sends as `message=` and why it ended as `error=`.
/// `TouchInput.swift` and `MouseInput.swift` pass each platform's devices.
@MainActor
final class SurfaceView: SessionView.SurfaceBase {
  private weak var host: SessionView?
  private var node: UInt32 = 0
  private var buffer = [UInt8](repeating: 0, count: 65_536)
  private var mounting = false
  /// Whether an event may wait for the end of this turn, or for the page that is about to show.
  private var waits = false
  private var told = false
  /// The scrolls that stay with the page: 1 for left and right, plus 2 for up and down.
  private var pans: UInt32 = 0
  let input = SurfaceInput()

  func attach(to host: SessionView, _ node: UInt32) {
    (self.host, self.node) = (host, node)
    listen()
  }

  /// Whether `touch-action` leaves a scroll in this direction to the page.
  func leaves(_ direction: CGPoint) -> Bool {
    pans & (abs(direction.x) > abs(direction.y) ? 1 : 2) != 0
  }

  override func mountIfNeeded() {
    guard handle == nil, failure == nil else { return }
    mounting = true
    super.mountIfNeeded()
    mounting = false
    waits = true
    turned()
  }

  /// Runs after each turn of the app, and before the messages that the turn posts.
  func turned() {
    if let handle, let session = host?.session,
      let generation = host?.snapshot?.node(node)?.generation
    {
      var length = 0
      if let args = exact_session_surface_args(session, node, generation, &length, &pans) {
        exact_world_set_args(handle, args, length)
      }
    }
    guard waits else { return }
    waits = false
    // An event runs a turn of its own, so it cannot start inside this one.
    DispatchQueue.main.async { [weak self] in self?.drainWorldOutputs() }
  }

  override func drainWorldOutputs() {
    while let host = ready, let message = take(exact_world_take_message) {
      host.postSurfaceEvent(node, .message, message)
    }
    if let text = take(exact_world_take_description) { describe(text) }
    super.drainWorldOutputs()
    if let host = ready, let failure, !told {
      told = true
      host.postSurfaceEvent(node, .imageerror, failure)
    }
    waits = ready == nil
  }

  /// The session, when it shows the page that an event would name.
  private var ready: SessionView? {
    guard !mounting, let host, host.takesSurfaceEvents else { return nil }
    return host
  }

  private func take(
    _ text: (OpaquePointer, UnsafeMutablePointer<UInt8>?, Int, UnsafeMutablePointer<Int>) -> Bool
  ) -> String? {
    guard let handle else { return nil }
    var length = 0
    let found = buffer.withUnsafeMutableBufferPointer {
      text(handle, $0.baseAddress, $0.count, &length)
    }
    return found ? String(decoding: buffer[..<length], as: UTF8.self) : nil
  }
}
