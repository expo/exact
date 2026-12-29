import AppKit
import AuthenticationServices
import ExactAppModules
import ExactModules

final class ForegroundApp: NSApplication {
  override var isActive: Bool { true }
}

final class Window: NSWindow {
  override var isVisible: Bool { true }
  let (events, signal) = AsyncStream.makeStream(of: String.self)
  var loginSheet: NSWindow?
  override var attachedSheet: NSWindow? {
    if loginSheet != nil { signal.yield("waiting for dismissal") }
    return loginSheet
  }
}

final class WebSheet: ASWebAuthenticationSession, @unchecked Sendable {
  @MainActor var window: Window {
    presentationContextProvider!.presentationAnchor(for: self) as! Window
  }

  override func start() -> Bool {
    MainActor.assumeIsolated {
      window.loginSheet = NSWindow()
      window.signal.yield("started")
    }
    return true
  }

  override func cancel() {
    MainActor.assumeIsolated { _ = window.signal.yield("cancelled") }
  }
}

@main struct GoogleSignIn {
  static let call = CallContext(
    sessionId: 1, generation: 1, owner: 1, requestId: 7, origin: .userGesture,
    userActivation: true, foreground: true)

  @MainActor static func bind(_ context: ExactModuleContext, _ window: Window) -> ExactSDKHost {
    let host = ExactSDKHost(anchor: window.contentView!)
    host.begin(call) { true }
    host.bind(context, call, grants: ["signin.google"])
    return host
  }

  @MainActor static func available(_ window: Window) async throws -> Bool {
    let other = ExactModuleContext()
    let host = bind(other, window)
    defer { host.close() }
    do {
      return try await other.present(call) { _, reply in
        reply.send(true)
        return {}
      }
    } catch ModuleCallError.busy {
      return false
    }
  }

  @MainActor static func main() async throws {
    _ = ForegroundApp.shared
    for destroy in [false, true] {
      let window = Window(
        contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: true)
      let module = ExactSignInModule(context: ExactModuleContext())
      let host = bind(module.context, window)
      defer { host.close() }
      let timeout = Task {
        try await Task.sleep(for: .seconds(10))
        print("Google sign-in still pending, destroy=\(destroy)")
        exit(1)
      }
      defer { timeout.cancel() }
      for length in [15, 257] {
        do {
          let nonce = String(repeating: "a", count: length)
          _ = try await module.signInWithGoogle(context: call, args: .init(nonce: nonce))
          fatalError("Google accepted a nonce of \(length) bytes")
        } catch ModuleCallError.custom("InvalidNonce", _) where length == 15 {
        } catch ModuleCallError.invalidArgument("nonce", _) where length == 257 {}
      }
      var events = window.events.makeAsyncIterator()
      let signIn = Task {
        defer { window.signal.yield("returned") }
        return try await module.signInWithGoogle(
          context: call, args: .init(nonce: "0123456789abcdef"))
      }
      let start = await events.next()
      precondition(start == "started")
      if destroy { module.destroy() } else { host.retire(call.requestId) }
      let stop = await events.next()
      precondition(stop == "cancelled")
      let next = await events.next()
      precondition(next == "waiting for dismissal")
      // The window is clear, but AppKit has yet to confirm dismissal.
      window.loginSheet = nil
      let early = try await available(window)
      precondition(!early)
      NotificationCenter.default.post(name: NSWindow.didEndSheetNotification, object: window)
      do {
        _ = try await signIn.value
        fatalError("cancelled call returned a credential")
      } catch ModuleCallError.cancelled(requestId: 7) {}
      let released = try await available(window)
      precondition(released)
    }
  }
}
