import Metal
import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    func fail(_ reason: String) -> Never {
      FileHandle.standardError.write(Data((reason + "\n").utf8))
      fatalError(reason)
    }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fail("missing card window") }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func view(_ name: String) -> NSView { host.views[id(name)!]! }
    func result() -> String { host.snapshot!.text(id("result")!) }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fail("waiting for \(label), got \(result())") }
        RunLoop.main.run(mode: .default, before: min(deadline, Date().addingTimeInterval(0.004)))
      }
    }
    until("the card") { id("listen") != nil }
    if !window.isKeyWindow { window.becomeKey() }
    window.layoutIfNeeded()
    window.displayIfNeeded()
    let card = view("card")
    let listen = view("listen")
    let start = listen.convert(CGPoint(x: listen.bounds.midX, y: listen.bounds.midY), to: nil)
    func send(_ type: NSEvent.EventType, _ dx: CGFloat, _ dy: CGFloat = 0) {
      window.sendEvent(
        NSEvent.mouseEvent(
          with: type, location: CGPoint(x: start.x + dx, y: start.y - dy), modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 0.5)!)
    }
    // Present the window offscreen so the layer samples include the current mouse event.
    var root = card.layer!
    while let parent = root.superlayer { root = parent }
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .bgra8Unorm, width: Int(root.bounds.width), height: Int(root.bounds.height),
      mipmapped: false)
    descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
    let texture = MTLCreateSystemDefaultDevice()!.makeTexture(descriptor: descriptor)!
    let queue = texture.device.makeCommandQueue()!
    let renderer = CARenderer(mtlTexture: texture, options: [kCARendererMetalCommandQueue: queue])
    renderer.layer = root
    renderer.bounds = root.bounds
    defer { renderer.layer = nil }
    let home = card.frame.origin
    func travel() -> CGPoint { CGPoint(x: card.frame.minX - home.x, y: card.frame.minY - home.y) }
    /// Everything follows the card's travel: a width of 360 points and a knee of 90.
    func check(_ when: String) {
      CATransaction.flush()
      renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
      renderer.addUpdate(renderer.bounds)
      renderer.render()
      renderer.endFrame()
      func shown(_ name: String) -> CALayer {
        guard let layer = view(name).layer?.presentation() else { fail("no layer for \(name)") }
        return layer
      }
      let x = travel().x
      let m = shown("card").transform
      // The axes of the turn, which the matrix has seen from a corner of the card.
      let (across, down) = (m.m11 - m.m14 * 180, m.m12 - m.m14 * 240)
      let turn = atan2(down, across) * 180 / .pi
      let angle = x / 64 * .pi / 180
      // The child keeps its resting perspective while the drag turns and scales it about its centre.
      let child = shown("tilted").transform
      let progress = min(max(x / 90, 0), 1)
      let centre = 60 * child.m14 + 40 * child.m24 + child.m44
      for (name, value, wanted) in [
        ("child centre x", (60 * child.m11 + 40 * child.m21 + child.m41) / centre, 60),
        ("child centre y", (60 * child.m12 + 40 * child.m22 + child.m42) / centre, 40),
        ("child turn", atan2(-child.m21, child.m22) * 180 / .pi, 18 * progress),
        ("child scale", hypot(child.m21, child.m22), 1 + 0.2 * progress),
        ("child perspective", child.m14 * 800, sin(6 * .pi / 180)),
        ("turn", turn, x / 20),
        ("width", hypot(across, down), cos(angle) * (1 + abs(x) / 36000)),
        ("perspective", m.m14 * 800, sin(angle) * (1 + abs(x) / 36000)),
        ("good", CGFloat(shown("good").opacity), min(max(x / 90, 0), 1)),
        ("again", CGFloat(shown("again").opacity), min(max(-x / 90, 0), 1)),
        ("actions", CGFloat(shown("actions").opacity), 1 - min(abs(x) / 18, 1)),
      ] where abs(value - wanted) > 0.02 {
        fail("\(when), at \(x): \(name) is \(value), not \(wanted)")
      }
    }
    func click() {
      send(.leftMouseDown, 0)
      send(.leftMouseUp, 0)
    }
    check("at rest")
    click()
    until("the first press") { result().hasSuffix("Listened: 1") }
    for way: CGFloat in [1, -1] {
      send(.leftMouseDown, 0)
      send(.leftMouseDragged, 20 * way)
      for place: CGFloat in [5, 18, 90, 60] {
        send(.leftMouseDragged, place * way, 120)
        guard abs(travel().x - place * way) < 0.01, abs(travel().y - 120) < 0.01 else {
          fail("the card is at \(travel())")
        }
        check("held")
      }
      send(.leftMouseUp, 60 * way, 120)
      var between = false
      until("the return") {
        check("returning")
        between = between || (abs(travel().x) > 1 && abs(travel().x) < 59)
        return travel() == .zero
      }
      guard between else { fail("the card did not spring back") }
      check("back")
      guard result() == "Swipe the card. Listened: 1" else { fail("graded \(result())") }
    }
    // The button under the mouse is invisible at this release, short of the knee.
    send(.leftMouseDown, 0)
    send(.leftMouseDragged, 30)
    send(.leftMouseUp, 30)
    until("the second return") { travel() == .zero }
    guard result().hasSuffix("Listened: 1") else { fail("a faded press ran") }
    // At 10 points the button is still visible.
    send(.leftMouseDown, 0)
    send(.leftMouseDragged, 20)
    send(.leftMouseDragged, 10)
    send(.leftMouseUp, 10)
    until("the press of a visible button") { result().hasSuffix("Listened: 2") }
    until("the third return") { travel() == .zero }
    send(.leftMouseDown, 0)
    send(.leftMouseDragged, 95)
    send(.leftMouseUp, 95)
    until("the grade") { result() == "Good. Listened: 2" }
  }
}
