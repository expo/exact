import Metal
import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func id(_ name: String) -> UInt32? {
      host.testIds.first { $0.value == name }?.key
    }
    func view(_ name: String) -> NSView? { id(name).flatMap { host.views[$0] } }
    func wait(_ name: @autoclosure () -> String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(5)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        if Date() > deadline { fatalError("waiting for " + name()) }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    wait("words") { view("w-42") != nil }
    let list = view("words") as! SceneScrollView
    let word = view("w-42")!
    func top(_ row: NSView) -> CGFloat { row.convert(row.bounds, to: list.flippedDoc).minY }
    func move() { precondition(host.performAccessiblePress(id("move")!)) }
    guard top(word) == 40 else { fatalError("word started at \(top(word))") }
    // The background window has no screen compositor. Attach the real
    // AppKit layer tree to an offscreen Core Animation destination.
    var root = word.layer!
    while let parent = root.superlayer { root = parent }
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .bgra8Unorm, width: Int(root.bounds.width), height: Int(root.bounds.height),
      mipmapped: false)
    descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
    guard let texture = MTLCreateSystemDefaultDevice()?.makeTexture(descriptor: descriptor) else {
      fatalError("missing offscreen render target")
    }
    let queue = texture.device.makeCommandQueue()!
    let renderer = CARenderer(
      mtlTexture: texture, options: [kCARendererMetalCommandQueue: queue])
    renderer.layer = root
    renderer.bounds = root.bounds
    // Advance the layer tree explicitly so a busy worker cannot run out
    // the transition before we sample it.
    let speed = root.speed
    let offset = root.timeOffset
    root.speed = 0
    root.timeOffset = 1
    defer {
      renderer.layer = nil
      root.timeOffset = offset
      root.speed = speed
    }
    func present() {
      CATransaction.flush()
      renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
      renderer.addUpdate(renderer.bounds)
      renderer.render()
      renderer.endFrame()
    }
    present()
    move()
    wait("new position") { top(word) == 200 }
    guard view("w-42") === word else { fatalError("word replaced") }
    root.timeOffset += 0.15
    present()
    let layer = word.layer!
    let y = top(word) + layer.presentation()!.position.y - layer.position.y
    if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
      precondition(y == 200)
    } else {
      precondition(y > 41 && y < 199, "word presented at \(y)")
    }
    root.timeOffset += 1
    present()
    move()
    wait("original order") { top(word) == 40 }
    root.timeOffset += 1
    present()
    let words = id("words")!
    guard scriptAppScroll(host, words, 129), scriptAppScrollSettle(host, words) else {
      fatalError("could not scroll the list")
    }
    host.flushMacScrollReports()
    func clipped() -> Bool { top(view("sa")!) - list.contentView.bounds.minY == -9 }
    wait("clipped first word") { clipped() }
    move()
    wait("restored clip at \(list.contentView.bounds.minY), sa at \(top(view("sa")!))") {
      top(view("sa")!) == 40 && clipped()
    }
    root.timeOffset += 0.15
    present()
    let first = view("sa")!.layer!
    guard let shown = first.presentation(), shown.position == first.position else {
      fatalError(
        "anchor slid from \(String(describing: first.presentation()?.position)) to \(first.position)"
      )
    }
    let detail = id("detail").flatMap { host.snapshot?.text($0) }
    guard detail == "Selected w-42" else {
      fatalError("lost selection \(String(describing: detail))")
    }
  }
}
