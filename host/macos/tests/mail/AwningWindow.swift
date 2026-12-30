import Metal
import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func layer(_ name: String) -> CALayer { host.views[id(name)]!.layer! }
    func track(_ name: String) -> CAKeyframeAnimation {
      layer(name).animation(forKey: "exact.keyframe.0.transform") as! CAKeyframeAnimation
    }
    func wait(_ line: Int = #line, _ done: () -> Bool) {
      let limit = Date().addingTimeInterval(8)
      while !done() {
        if Date() >= limit { fatalError("awning did not settle at line \(line)") }
        window.layoutIfNeeded()
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    wait { host.testIds.values.contains("reverse") }
    var errors = [String]()
    func check(_ name: String, _ actual: CGFloat, _ expected: CGFloat) {
      if abs(actual - expected) > 0.00001 {
        errors.append("\(name) got \(actual), expected \(expected)")
      }
    }
    func value(_ name: String, at t: Double = 0) -> CATransform3D {
      let a = track(name)
      let i = a.keyTimes?.lastIndex(where: { $0.doubleValue <= t }) ?? 0
      return (a.values![i] as! NSValue).caTransform3DValue
    }
    check("implicit", value("rest").m21, tan(-3 * .pi / 180) * 1.06)
    check("scale Y", value("scale").m22, 0.53)
    followMacSwipe(host, id("card"), 32)
    check("drag", value("drag").m21, tan(-0.5 * .pi / 180) * 1.03)
    check("steps", value("steps").m22, 1.04)
    check("reverse", value("reverse", at: 0.26).m22, 1.03)
    guard let device = MTLCreateSystemDefaultDevice() else { fatalError("missing Metal device") }
    // Capture both tracks before the first flush removes them from the background window.
    let cases = [("delay", 0.5), ("jump", 1.0)].map { name, end in
      let animation = track(name)
      check(name, animation.duration, end)
      return (layer(name), animation.beginTime, end, keyframeAnimations(layer(name)))
    }
    for (box, start, end, tracks) in cases {
      drawKeyframes(box, start, [end / 2, end, end + 0.1], device, side: 256, animations: tracks) {
        i, ink in
        i == 0 ? ink.height == 43 : ink.height == 41
      }
    }
    check("shear after layout", layer("pad").transform.m21, 1)
    check("flip at rest", layer("flip").transform.m11, 1)
    check("flip in motion", value("flip").m11, 1)
    check("none scale", layer("none").transform.m11, 2)
    check("none origin", layer("none").transform.m41, 0)
    let pad = host.views[id("pad")]!
    let location = pad.convert(NSPoint(x: 40, y: 30), to: nil)
    for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
      window.sendEvent(
        NSEvent.mouseEvent(
          with: type, location: location, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime,
          windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1,
          pressure: 0.5)!)
    }
    wait { host.snapshot?.text(id("offset")) != "" }
    let local = host.snapshot!.text(id("offset"))
    if local != "10,30" { errors.append("pointer at \(local), expected 10,30") }
    let moving = layer("moving")
    let centre = layer("centre")
    // The background window needs a compositor to deliver the end of the transition.
    var root = centre
    while let parent = root.superlayer { root = parent }
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .bgra8Unorm, width: Int(root.bounds.width), height: Int(root.bounds.height),
      mipmapped: false)
    descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
    let renderer = CARenderer(mtlTexture: device.makeTexture(descriptor: descriptor)!, options: nil)
    renderer.layer = root
    renderer.bounds = root.bounds
    defer { renderer.layer = nil }
    func present() {
      CATransaction.flush()
      renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
      renderer.addUpdate(renderer.bounds)
      renderer.render()
      renderer.endFrame()
    }
    centre.speed = 0
    centre.timeOffset = 10
    moving.speed = 0
    moving.timeOffset = 10
    precondition(host.performAccessiblePress(id("resize")))
    wait { layer("scale").transform.m11 == 2 }
    check("shear after resize", layer("none").transform.m21, 2)
    check("new scale X", value("scale").m11, 2)
    check("new scale Y", value("scale").m22, 1.06)
    func transition() -> CAKeyframeAnimation {
      moving.animation(forKey: "exact.transform") as! CAKeyframeAnimation
    }
    func corner(_ t: Double, _ degrees: Double, _ scale: Double) {
      let a = transition()
      let values = a.values!
      let index = Int((t * Double(values.count - 1)).rounded())
      let m = (values[index] as! NSValue).caTransform3DValue
      let point = CGPoint(x: 0, y: 40).applying(CATransform3DGetAffineTransform(m))
      check("corner x", point.x, tan(degrees * .pi / 180) * scale * 40)
      check("corner y", point.y, scale * 40)
    }
    let start = transition().beginTime
    check("start", start, 10)
    moving.timeOffset = start + 0.15
    let box = host.views[id("moving")]!
    box.frame.origin.x += 5
    window.layoutIfNeeded()
    check("destination after layout", moving.transform.m21, tan(.pi / 3) * 2)
    corner(0.5, 30, 1.5)
    let forward = keyframeAnimations(moving)
    centre.timeOffset = start + 0.15
    present()
    precondition(host.performAccessiblePress(id("grow")))
    wait { centre.bounds.height == 80 }
    let resized = centre.animation(forKey: "exact.transform") as! CAKeyframeAnimation
    check("clock after resize", resized.beginTime, start)
    let values = resized.values!
    let midpoint = (values[values.count / 2] as! NSValue).caTransform3DValue
    check("pivot after resize", midpoint.m41, -40 * tan(.pi / 6))
    if host.snapshot!.text(id("result")) != "" { errors.append("early completion") }
    present()
    centre.beginTime = CACurrentMediaTime() - centre.timeOffset
    centre.timeOffset = 0
    centre.speed = 1
    wait {
      present()
      return host.snapshot!.text(id("result")) == "done"
    }
    precondition(host.performAccessiblePress(id("reset")))
    wait { moving.transform.m21 == 0 }
    check("shortened reversal", transition().duration, 0.15)
    corner(0, 30, 1.5)
    corner(0.5, 15, 1.25)
    drawKeyframes(moving, start, [0.15], device, side: 256, animations: forward) { _, ink in
      abs(ink.width - 135) <= 1 && abs(ink.height - 60) <= 1
    }
    precondition(host.performAccessiblePress(id("instant")))
    wait { moving.transform.m21 != 0 }
    if moving.animation(forKey: "exact.transform") != nil { errors.append("still motion") }
    MacTransitions.reset(box)
    if moving.value(forKey: "exactFunctions") != nil { errors.append("stale functions") }
    _ = placeMacView(pad, pad.frame, id("resize"), host.snapshot!)
    precondition(CATransform3DIsIdentity(pad.layer!.transform))
    if !errors.isEmpty { fatalError(errors.joined(separator: "\n")) }
  }
}
