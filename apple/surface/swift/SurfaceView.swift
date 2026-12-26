import Foundation

/// The view of each canvas in an app with `surfaces` (LLP 1009). It passes the canvas's
/// arguments in, and raises what the surface sends as `message=` and why it ended as `error=`.
@MainActor
final class SurfaceView: SessionView.SurfaceBase {
  private weak var host: SessionView?
  private var node: UInt32 = 0
  private var buffer = [UInt8](repeating: 0, count: 65_536)
  private var mounting = false
  /// Whether an event may wait for the end of this turn, or for the page that is about to show.
  private var waits = false
  private var told = false

  func attach(to host: SessionView, _ node: UInt32) {
    (self.host, self.node) = (host, node)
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
      if let args = exact_session_surface_args(session, node, generation, &length) {
        exact_world_set_args(handle, args, length)
      }
    }
    guard waits else { return }
    waits = false
    // An event runs a turn of its own, so it cannot start inside this one.
    DispatchQueue.main.async { [weak self] in self?.drainWorldOutputs() }
  }

  override func drainWorldOutputs() {
    while let host = ready, let message = takeMessage() {
      host.postSurfaceEvent(node, .message, message)
    }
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

  private func takeMessage() -> String? {
    guard let handle else { return nil }
    var length = 0
    let found = buffer.withUnsafeMutableBufferPointer {
      exact_world_take_message(handle, $0.baseAddress, $0.count, &length)
    }
    return found ? String(decoding: buffer[..<length], as: UTF8.self) : nil
  }
}
