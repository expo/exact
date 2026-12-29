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
    func wait(_ done: () -> Bool) {
      let limit = Date().addingTimeInterval(8)
      while !done() {
        precondition(Date() < limit, "missing awning")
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
    precondition(host.performAccessiblePress(id("resize")))
    wait { layer("scale").transform.m11 == 2 }
    check("new scale X", value("scale").m11, 2)
    check("new scale Y", value("scale").m22, 1.06)
    if !errors.isEmpty { fatalError(errors.joined(separator: "\n")) }
  }
}
