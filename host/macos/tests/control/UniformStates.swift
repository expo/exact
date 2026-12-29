extension ExactMacAppDelegate {
  /// The renderer shows what a state changes, and the views over its drawing do not cover it.
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    NSApp.finishLaunching()
    guard let host = sessionView else { fatalError("no window") }
    let deadline = Date().addingTimeInterval(8)
    func turn() { _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05)) }
    while host.testIds.count < 2, Date() < deadline { turn() }
    func view(_ name: String) -> NSView {
      host.views[host.testIds.first { $0.value == name }!.key]!
    }
    let picture = FileManager.default.temporaryDirectory.appendingPathComponent("states.png")
    let named: [(String, [CGFloat])] = [
      ("black", [0, 0, 0]), ("white", [1, 1, 1]), ("red", [1, 0, 0]), ("green", [0, 1, 0]),
      ("blue", [0, 0, 1]),
    ]
    // The screen's profile moves a colour, so this gives the nearest of those that the page has.
    func colour(_ x: Int, _ y: Int) -> String {
      _ = try! host.captureSnapshotPNG(to: picture)
      let image = NSBitmapImageRep(data: try! Data(contentsOf: picture))!
      let scale = image.pixelsWide / Int(host.bounds.width)
      let seen = image.colorAt(x: x * scale, y: y * scale)!
      let parts = [seen.redComponent, seen.greenComponent, seen.blueComponent]
      func away(_ from: [CGFloat]) -> CGFloat {
        zip(from, parts).map { ($0 - $1) * ($0 - $1) }.reduce(0, +)
      }
      return named.min { away($0.1) < away($1.1) }!.0
    }
    // The key's ground and its black letter, and what is in the box that comes.
    func shows(_ what: String, _ ground: String, _ box: String) {
      let wanted = [ground, "black", box]
      func shown() -> [String] { [colour(10, 40), colour(50, 40), colour(50, 150)] }
      while shown() != wanted, Date() < deadline { turn() }
      if shown() != wanted { fatalError("\(what): \(shown()), not \(wanted)") }
    }
    let key = view("key") as! SceneControlView
    shows("at rest", "white", "white")
    host.updateHover(key)
    shows("under the pointer", "blue", "white")
    // The layer of the key's view, which the host scales, holds the key's drawing.
    func isLifted() -> Bool {
      key.layer?.sublayers?.contains { $0.zPosition == uniformDepth } == true
    }
    if isLifted() { fatalError("the key is apart before a press") }
    host.press.hold(key, true, host)
    shows("pressed", "red", "white")
    if !isLifted() { fatalError("the key's drawing does not follow its view") }
    if key.layer?.animation(forKey: "exact.press.background") != nil {
      fatalError("the view covers the letter")
    }
    host.press.hold(key, false, host)
    shows("let go", "blue", "white")
    host.updateHover(view("shy"))
    shows("beside it", "white", "green")
    host.updateHover(nil)
    shows("at rest again", "white", "white")
    while isLifted(), Date() < deadline { turn() }
    if isLifted() { fatalError("the key stayed apart") }
  }
}
