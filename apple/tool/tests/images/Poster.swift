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
    let box = CGRect(x: 0, y: 80, width: 180, height: 180)
    let view = SceneVideoView(frame: box)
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
    view.frame = box
    let clip = "assets/clip.mp4"
    let flags: UInt32 = 1 | 4 | 16 | 32
    func show() {
      view.showPoster("assets/cover.png", kind: 1, fit: 2, loader: loader)
    }
    func picture() -> SceneImageView? {
      (view.controls as? AVPlayerViewController)?.contentOverlayView?.subviews
        .compactMap { $0 as? SceneImageView }.first
    }
    view.configure(
      source: clip + "\0" + String(1.0.bitPattern, radix: 16) + "\0",
      flags: 1 | 4 | 16 | 1024, fit: 2, label: "")
    show()
    guard
      await until({
        (view.player?.currentTime().seconds ?? 0) >= 1 && view.playerLayer.isReadyForDisplay
      })
    else { return "part" }
    if !view.subviews.contains(where: { ($0 as? SceneImageView)?.displayedImage != nil }) {
      return "startTime"
    }
    view.resetRecycledVideo()
    view.frame = box
    view.configure(source: clip, flags: flags, fit: 2, label: "")
    show()
    guard await until({ picture()?.displayedImage != nil }) else { return "before loop" }
    let original = view.player?.currentItem
    view.configure(source: clip, flags: flags | 2, fit: 2, label: "")
    show()
    guard
      await until({
        view.resumeAt == nil && view.player?.currentItem !== original
          && view.player?.currentItem?.status == .readyToPlay
      })
    else { return "loop" }
    guard picture()?.displayedImage != nil else { return "loop lost poster" }
    await view.player?.seek(
      to: CMTime(seconds: 2, preferredTimescale: 600),
      toleranceBefore: .zero, toleranceAfter: .zero)
    if !(await until({ picture() == nil })) { return "scrub" }
    view.resetRecycledVideo()
    view.frame = box
    view.configure(source: clip, flags: flags, fit: 2, label: "")
    // The host reports a video without a poster too.
    view.showPoster("", kind: 0, fit: 2, loader: loader)
    view.player?.play()
    guard await until({ (view.player?.currentTime().seconds ?? 0) > 0.2 }) else {
      return "late play"
    }
    view.player?.pause()
    show()
    if picture() != nil { return "late" }
    view.resetRecycledVideo()
    show()
    if view.subviews.contains(where: { $0 is SceneImageView }) { return "zero" }
    view.frame = box
    view.layoutIfNeeded()
    guard await until({ view.subviews.contains { ($0 as? SceneImageView)?.displayedImage != nil } })
    else { return "layout" }
    view.resetRecycledVideo()
    if view.subviews.contains(where: { $0 is SceneImageView }) { return "reuse" }

    func cover() -> SceneImageView? {
      picture() ?? view.subviews.compactMap { $0 as? SceneImageView }.first
    }
    func author(_ start: Double? = nil, position: Float = -1, poster: Bool = true) {
      view.resetRecycledVideo()
      view.frame = box
      let times = start.map { "\0" + String($0.bitPattern, radix: 16) + "\0" }
      view.configure(
        source: clip + (times ?? ""), flags: 1 | 4 | 16 | (times == nil ? 0 : 1024), fit: 2,
        label: "", position: position)
      view.showPoster(poster ? "assets/cover.png" : "", kind: 1, fit: 2, loader: loader)
    }
    func ready() async -> Bool {
      await until {
        view.player?.currentItem?.status == .readyToPlay
          && view.playerLayer.isReadyForDisplay && view.resumeAt == nil
          && (view.playerLayer.isHidden || cover() == nil)
      }
    }
    func seek(_ seconds: Double) {
      view.player!.seek(
        to: CMTime(seconds: seconds, preferredTimescale: 600),
        toleranceBefore: .zero, toleranceAfter: .zero)
    }

    // The poster's address arrives after the film played and went back to its first frame.
    author(poster: false)
    guard await ready() else { return "film without a poster" }
    view.player!.play()
    guard await until({ view.player!.currentTime().seconds > 0.2 }) else { return "early play" }
    view.player!.pause()
    await view.player!.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero)
    show()
    if cover() != nil { return "poster after an early play" }

    author(1, position: 1)
    guard await until({ view.playerLayer.isReadyForDisplay && cover() == nil }) else {
      return "currentTime at startTime"
    }
    author()
    guard await ready(), cover()?.displayedImage != nil else { return "before a seek to 0" }
    view.seek(to: 0)
    guard await until({ cover() == nil }) else { return "a seek to 0" }
    // The controls move the player without the view.
    for back in [0.5, 0.9] {
      author(1)
      guard await ready(), cover()?.displayedImage != nil else { return "before startTime" }
      seek(back)
      guard await until({ cover() == nil }) else { return "a move to \(back)" }
    }

    // A page that goes away keeps its picture and cancels one that still loads.
    let argument = CommandLine.arguments.firstIndex(of: "--image-base")!
    let base = CommandLine.arguments[argument + 1]
    author(poster: false)
    view.showPoster(base + "/fast", kind: 0, fit: 2, loader: loader)
    guard await until({ cover()?.displayedImage != nil }) else { return "remote poster" }
    view.stop(keepingDisplay: true)
    if cover()?.displayedImage == nil { return "a leaving page lost its poster" }
    author(poster: false)
    view.showPoster(base + "/slow", kind: 0, fit: 2, loader: loader)
    func waits() -> Bool { loader.flights.values.contains { !$0.demands.isEmpty } }
    guard waits() else { return "remote request" }
    view.stop(keepingDisplay: true)
    return waits() ? "a leaving page kept its request" : "ok"
  }
}
