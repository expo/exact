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
      if name == "gone" {
        return layers("parent").compactMap { $0.name == "exact.exit" ? "ghost" : nil }
      }
      return layers(name).flatMap { $0.animationKeys() ?? [] }
        .filter { $0.hasPrefix("exact") && !$0.contains(".fill") }
    }
    // Core Animation discards the tracks of a window that is not on the screen.
    window.orderFrontRegardless()
    spin(0.5)
    func until(_ message: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(4)
      while !ready() {
        if Date() >= limit { fatalError(message) }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    func departing() -> CALayer? {
      layers("holder").first { $0.name == "exact.exit" }
    }
    press("toggle")
    until("Tooltip did not fade") {
      guard let opacity = departing()?.presentation()?.opacity else { return false }
      return opacity < 0.65
    }
    let turn = departing()!.presentation()!.opacity
    let returned = CACurrentMediaTime()
    press("toggle")
    until("Tooltip did not return") { find("tip") != nil }
    guard departing() == nil else { fatalError("two copies of Tooltip") }
    let tip = layers("tip")[0]
    until("missing Tooltip layer") { tip.superlayer != nil && tip.presentation() != nil }
    let first = tip.presentation()!.opacity
    guard abs(first - turn) < 0.1 else { fatalError("Tooltip jumped from \(turn) to \(first)") }
    until("Tooltip stayed faded") { tip.presentation()?.opacity == 1 }
    let duration = CACurrentMediaTime() - returned
    guard abs(duration - 2 * Double(1 - turn)) < 0.25 else {
      fatalError("Tooltip took \(duration) seconds to return from \(turn)")
    }
    func run(
      _ name: String, atLeast seconds: Double, older: String? = nil, _ during: () -> Void = {}
    ) {
      let before = text("log")
      let start = Date()
      press("go-\(name)")
      spin(0.15)
      let played = tracks(name)
      if played.isEmpty { fatalError("\(name) played nothing") }
      during()
      until("\(name) had no answer for \(played)") { text("log") != before }
      let took = Date().timeIntervalSince(start)
      let left = tracks(name)
      let ended = older.map { left.contains($0) } ?? left.isEmpty
      if took < seconds || !ended || text("log") != before + name {
        fatalError("\(name) answered \(text("log")) after \(took) with \(left) left")
      }
    }
    for name in ["scale", "turn", "steps", "fill", "round", "edge"] { run(name, atLeast: 0.3) }
    // The keyframes start again at the new width and keep their clock.
    run("swing", atLeast: 0.6) { press("widen") }
    run("spin", atLeast: 0.6) { press("resize") }
    run("repaint", atLeast: 0.6) { press("widen") }
    run("gone", atLeast: 0.6)
    // Neither the fill nor the turn that started with prime belongs to the next update.
    press("prime")
    run("fresh", atLeast: 0.3, older: "exact.backgroundColor")
    press("pause")
    run("resume", atLeast: 0.3)
    run("partial", atLeast: 0.3, older: "exact.rotate")
    // The system discards the playback after an update that leaves the card alone.
    run("fade", atLeast: 0.15) {
      press("tick")
      until("tick did not publish") { text("count") == "1" }
      for layer in layers("fade") { layer.removeAllAnimations() }
    }
  }
}
