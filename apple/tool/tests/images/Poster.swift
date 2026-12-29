import AVKit
import UIKit

@main final class PosterProbe: UIResponder, UIApplicationDelegate, UIWindowSceneDelegate {
  var window: UIWindow?
  func application(
    _ application: UIApplication, configurationForConnecting session: UISceneSession,
    options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let configuration = UISceneConfiguration(name: "Poster", sessionRole: session.role)
    configuration.delegateClass = PosterProbe.self
    return configuration
  }

  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions
  ) {
    let window = UIWindow(windowScene: scene as! UIWindowScene)
    self.window = window
    let root = UIViewController()
    window.rootViewController = root
    window.makeKeyAndVisible()
    Task { @MainActor in
      let result = await exercise(root.view)
      let directory = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      try! JSONSerialization.data(withJSONObject: ["passed": result == "ok", "step": result]).write(
        to: directory.appendingPathComponent("poster.json"), options: .atomic)
    }
  }

  func exercise(_ parent: UIView) async -> String {
    let loader = ImageLoader()
    let view = SceneVideoView(frame: CGRect(x: 0, y: 80, width: 180, height: 180))
    parent.addSubview(view)
    func until(_ test: () -> Bool) async -> Bool {
      let end = Date().addingTimeInterval(5)
      while !test() {
        if Date() > end { return false }
        try? await Task.sleep(nanoseconds: 50_000_000)
      }
      return true
    }
    view.configure(source: "assets/clip.mp4", flags: 1 | 4 | 16 | 32, fit: 2, label: "")
    guard let player = view.player, let item = player.currentItem,
      let face = view.controls as? AVPlayerViewController, let overlay = face.contentOverlayView
    else { return "player" }
    player.removeAllItems()
    func poster() -> SceneImageView? {
      overlay.subviews.compactMap { $0 as? SceneImageView }.first
    }
    view.showPoster("assets/cover.png", kind: 1, fit: 2, loader: loader)
    guard await until({ poster()?.displayedImage != nil }),
      poster()?.contentMode == .scaleAspectFit
    else { return "poster" }
    let first = poster()
    view.showPoster("rotated.png", kind: 1, fit: 3, loader: loader)
    guard first?.superview == nil, first?.displayedImage == nil else { return "old picture" }
    view.showPoster("assets/cover.png", kind: 1, fit: 2, loader: loader)
    guard await until({ poster()?.displayedImage != nil }), poster() !== first else {
      return "replacement"
    }
    player.insert(item, after: nil)
    guard await until({ face.isReadyForDisplay }), poster()?.displayedImage != nil else {
      return "paused frame"
    }
    player.play()
    guard await until({ player.currentTime().seconds > 0 && poster() == nil }) else {
      return "play"
    }
    player.pause()
    view.showPoster("cover.png", kind: 1, fit: 2, loader: loader)
    guard poster() == nil else { return "pause" }
    view.configure(source: "", flags: 1, fit: 2, label: "")
    view.showPoster("assets/cover.png", kind: 1, fit: 2, loader: loader)
    guard
      await until({
        view.subviews.compactMap { $0 as? SceneImageView }.first?.displayedImage != nil
      })
    else { return "new source" }
    view.resetRecycledVideo()
    return view.subviews.contains { $0 is SceneImageView } ? "reuse" : "ok"
  }
}
