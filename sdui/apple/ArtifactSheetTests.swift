import UIKit
import WebKit

/// Opens a document in the artifact sheet. It asks a server on this machine in each way of `roads`.
/// The same document in a plain web view reaches the server in each of them.
@main
final class ArtifactSheetTests: UIResponder, UIApplicationDelegate, UIWindowSceneDelegate {
  var window: UIWindow?

  func application(
    _ application: UIApplication, configurationForConnecting session: UISceneSession,
    options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
    configuration.delegateClass = Self.self
    return configuration
  }

  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions
  ) {
    let window = UIWindow(windowScene: scene as! UIWindowScene)
    let root = UIViewController()
    window.rootViewController = root
    window.makeKeyAndVisible()
    self.window = window
    Task { @MainActor in
      let failure = await Self.failure(root)
      print(failure.map { "ARTIFACT_SHEET_FAILED \($0)" } ?? "ARTIFACT_SHEET_PASSED")
      fflush(stdout)
      exit(failure == nil ? 0 : 1)
    }
  }

  @MainActor static func failure(_ root: UIViewController) async -> String? {
    func wait(_ done: () -> Bool) async -> Bool {
      for _ in 0..<3000 where !done() { try? await Task.sleep(nanoseconds: 10_000_000) }
      return done()
    }
    let closed = Server()
    let open = Server()
    let bridge = ExactSduiSessionBridge(sessionId: 1, envelopeDigest: 1, viewportHeight: 800)
    bridge.presentArtifactSheet(
      from: root, artifactId: "network", html: document(closed.ports))
    guard let sheet = root.presentedViewController?.view as? WKWebView else {
      return "no web view in the sheet"
    }
    guard await wait({ sheet.title?.isEmpty == false }) else {
      return "the document did not run"
    }
    // A secure context has more interfaces, and some of them reach the network.
    guard sheet.title == "secure context: false" else { return sheet.title! }

    // The same document, later and without the sheet, reaches every port.
    let plain = WKWebView(frame: CGRect(x: 0, y: 0, width: 200, height: 200))
    root.view.addSubview(plain)
    plain.loadHTMLString(document(open.ports), baseURL: nil)
    guard await wait({ open.arrived() == roads }) else { return "only \(open.arrived())" }
    let reached = closed.arrived()
    withExtendedLifetime(bridge) {}
    return reached.isEmpty ? nil : "reached by " + reached.joined(separator: ", ")
  }
}
