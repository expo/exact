import AuthenticationServices
import ExactAppModules
import ExactModules

@MainActor var dismissalLimit = Duration.seconds(60)

enum Ending: CaseIterable {
  case sheetGone, windowClosed, sheetStays
}

#if os(macOS)
  import AppKit

  final class ForegroundApp: NSApplication {
    override var isActive: Bool { true }
  }

  final class Window: NSWindow {
    let (events, signal) = AsyncStream.makeStream(of: String.self)
    var loginSheet: NSWindow?
    var closed = false
    override var isVisible: Bool { !closed }
    override var attachedSheet: NSWindow? {
      if loginSheet != nil { signal.yield("waiting for dismissal") }
      return loginSheet
    }

    static func make() -> Window {
      _ = ForegroundApp.shared
      let window = Window(
        contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: true)
      window.isReleasedWhenClosed = false
      return window
    }
    func host() -> ExactSDKHost { ExactSDKHost(anchor: contentView!) }
    func begin(_ host: ExactSDKHost, _ call: CallContext) { host.begin(call) { true } }
    func showSheet() { loginSheet = NSWindow() }
    func hideSheet() { loginSheet = nil }
    override func close() {
      closed = true
      super.close()
    }
    func reopen() { closed = false }
  }
#else
  import UIKit

  final class ActiveScene: UIWindowScene {
    override var activationState: UIScene.ActivationState { .foregroundActive }
  }

  final class PageView: UIView {
    var hostWindow: Window?
    override var window: UIWindow? { hostWindow }
  }

  final class Page: UIViewController {
    var sheet: UIViewController?
    override func loadView() { view = PageView() }
    override var presentedViewController: UIViewController? {
      if sheet != nil { (view as! PageView).hostWindow!.signal.yield("waiting for dismissal") }
      return sheet
    }
  }

  final class Window: UIWindow {
    var page: Page!
    var scene: UIWindowScene!
    var events: AsyncStream<String>!
    var signal: AsyncStream<String>.Continuation!
    override var windowScene: UIWindowScene? {
      get { scene }
      set { scene = newValue }
    }

    // A program without an app has no scene, so UIKit's initializers would trap.
    static func bare<T: UIResponder>(_ type: T.Type) -> T {
      let raw = class_createInstance(type, 0) as AnyObject
      return Unmanaged.passRetained(raw).takeUnretainedValue() as! T
    }
    static func make() -> Window {
      let window = bare(Window.self)
      (window.events, window.signal) = AsyncStream.makeStream(of: String.self)
      window.scene = bare(ActiveScene.self)
      window.page = Page()
      (window.page.view as! PageView).hostWindow = window
      return window
    }
    func host() -> ExactSDKHost { ExactSDKHost(anchor: page.view) }
    func begin(_ host: ExactSDKHost, _ call: CallContext) {
      host.begin(call, resolve: { [page] _ in page }) { true }
    }
    func showSheet() { page.sheet = UIViewController() }
    func hideSheet() { page.sheet = nil }
  }
#endif

final class WebSheet: ASWebAuthenticationSession, @unchecked Sendable {
  @MainActor var window: Window {
    presentationContextProvider!.presentationAnchor(for: self) as! Window
  }

  override func start() -> Bool {
    MainActor.assumeIsolated {
      window.showSheet()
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
    let host = window.host()
    window.begin(host, call)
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

  @MainActor static func check(_ ending: Ending, destroy: Bool) async throws {
    dismissalLimit = ending == .sheetStays ? .milliseconds(200) : .seconds(60)
    let window = Window.make()
    let module = ExactSignInModule(context: ExactModuleContext())
    let host = bind(module.context, window)
    defer { host.close() }
    let timeout = Task {
      try await Task.sleep(for: .seconds(10))
      print("Google sign-in still pending, \(ending), destroy=\(destroy)")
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
    // The second look shows that the first one kept the call waiting.
    for _ in 0..<2 {
      let next = await events.next()
      precondition(next == "waiting for dismissal")
    }
    switch ending {
    case .sheetGone: window.hideSheet()
    case .windowClosed:
      #if os(macOS)
        window.close()
      #endif
    case .sheetStays: break
    }
    do {
      _ = try await signIn.value
      fatalError("cancelled call returned a credential")
    } catch ModuleCallError.cancelled(requestId: 7) {}
    // Another screen needs a visible window without a sheet, and the reservation.
    window.hideSheet()
    #if os(macOS)
      window.reopen()
    #endif
    let released = try await available(window)
    precondition(released)
  }

  @MainActor static func main() async throws {
    for ending in Ending.allCases {
      #if !os(macOS)
        if ending == .windowClosed { continue }
      #endif
      for destroy in [false, true] { try await check(ending, destroy: destroy) }
    }
    print("passed")
    exit(0)
  }
}
