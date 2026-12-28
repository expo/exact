extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String { find(name).flatMap { host.snapshot?.text($0) } ?? "" }
    func spin(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
    func press(_ name: String) {
      guard let id = find(name), host.performAccessiblePress(id) else {
        fatalError("press \(name)")
      }
    }
    func layers(_ name: String) -> [CALayer] {
      let layer = host.views[find(name)!]!.layer!
      return [layer] + (layer.sublayers ?? [])
    }
    func tracks(_ name: String) -> [String] {
      layers(name).flatMap { $0.animationKeys() ?? [] }
        .filter { $0.hasPrefix("exact") && !$0.contains(".fill") }
    }
    // Core Animation discards the tracks of a window that is not on the screen.
    window.orderFrontRegardless()
    spin(0.5)
    func run(_ name: String, atLeast seconds: Double, _ during: () -> Void = {}) {
      let before = text("log")
      let start = Date()
      press("go-\(name)")
      spin(0.15)
      let played = tracks(name)
      if played.isEmpty { fatalError("\(name) played nothing") }
      during()
      while text("log") == before {
        if Date().timeIntervalSince(start) > 4 { fatalError("\(name) had no answer: \(played)") }
        spin(0.01)
      }
      let took = Date().timeIntervalSince(start)
      if took < seconds || !tracks(name).isEmpty || text("log") != before + name {
        fatalError("\(name) answered \(text("log")) after \(took) with \(tracks(name)) left")
      }
    }
    for name in ["scale", "turn", "steps", "fill", "round", "edge"] { run(name, atLeast: 0.3) }
    // The keyframes start again at the new width and keep their clock.
    run("swing", atLeast: 0.6) { press("widen") }
    // The system discards the playback after an update that leaves the card alone.
    run("fade", atLeast: 0.15) {
      press("tick")
      while text("count") != "1" { spin(0.01) }
      for layer in layers("fade") { layer.removeAllAnimations() }
    }
  }
}
