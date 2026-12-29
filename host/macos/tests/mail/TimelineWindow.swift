import Metal
import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    // Change the preference in this process only.
    let motion = class_getInstanceMethod(
      NSWorkspace.self, #selector(getter: NSWorkspace.accessibilityDisplayShouldReduceMotion))!
    var reduced = false
    let read: @convention(block) (NSWorkspace) -> Bool = { _ in reduced }
    let original = method_setImplementation(motion, imp_implementationWithBlock(read))
    defer { imp_removeBlock(method_setImplementation(motion, original)) }
    func reduceMotion(_ value: Bool) {
      reduced = value
      NSWorkspace.shared.notificationCenter.post(
        name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
    }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func view(_ name: String) -> NSView { host.views[id(name)]! }
    func check(_ valid: Bool, _ message: @autoclosure () -> String) {
      guard !valid else { return }
      FileHandle.standardError.write(Data(message().utf8))
      fatalError()
    }
    func wait(_ ready: () -> Bool) {
      let end = Date().addingTimeInterval(10)
      while !ready() {
        check(Date() < end, "waiting for the timeline layout")
        RunLoop.main.run(mode: .default, before: end)
      }
    }
    wait { host.testIds.values.contains("c") }
    window.layoutIfNeeded()
    window.displayIfNeeded()
    check(!window.isKeyWindow, "window took focus")
    let strip = view("strip") as! SceneScrollView
    let clip = strip.contentView
    var root = strip.layer!
    while let parent = root.superlayer { root = parent }
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .bgra8Unorm, width: Int(root.bounds.width), height: Int(root.bounds.height),
      mipmapped: false)
    descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
    let texture = MTLCreateSystemDefaultDevice()!.makeTexture(descriptor: descriptor)!
    let renderer = CARenderer(mtlTexture: texture, options: nil)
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
    var readings: [String: [CGFloat]] = [:]
    func opacity(_ name: String, _ expected: CGFloat) {
      let actual = CGFloat(view(name).layer!.presentation()!.opacity)
      readings[name, default: []].append(actual)
      check(abs(actual - expected) < 0.02, "\(name) was \(actual), expected \(expected)")
    }
    let cards = (view("cards") as! SceneScrollView).contentView
    present()
    opacity("a", 0.5)
    opacity("b", 0)
    cards.scroll(to: CGPoint(x: 100, y: 0))
    present()
    opacity("a", 0.75)
    opacity("b", 0.25)
    check(host.performAccessiblePress(id("jump")), "jump was refused")
    wait { clip.bounds.minX == 100 }
    present()
    opacity("bar", 0.25)
    host.flushMacScrollReports()
    strip.isLiveScrolling = true
    let reports = host.scrollReports.postedCount
    let revision = host.snapshot!.header.revision
    func sample(_ x: CGFloat, _ values: [CGFloat]) {
      clip.setBoundsOrigin(CGPoint(x: x, y: 0))
      present()
      for (name, value) in zip(["cover", "contain", "entry", "exit"], values) {
        opacity(name, value)
      }
      opacity("bar", x / 400)
      host.flushMacScrollReports()
    }
    sample(100, [0, 0, 0, 0])
    sample(150, [1 / 6, 0, 0.5, 0])
    sample(250, [0.5, 0.5, 1, 0])
    opacity("other", 0.5)
    sample(350, [5 / 6, 1, 1, 0.5])
    sample(400, [1, 1, 1, 1])
    let wheel = MacLineWheel(strip)
    strip.lineWheel = wheel
    let duration = wheel.aim(at: CGPoint(x: 100, y: 0), now: 1)
    for step in 1...5 {
      wheel.advance(to: 1 + duration * Double(step) / 6)
      present()
      let x = clip.bounds.minX
      check(x > 100 && x < 400, "wheel step \(step) reached \(x)")
      opacity("cover", (x - 100) / 300)
      opacity("bar", x / 400)
      host.flushMacScrollReports()
    }
    wheel.advance(to: .infinity)
    check(clip.bounds.minX == 100, "wheel stopped at \(clip.bounds.minX)")
    host.flushMacScrollReports()
    check(
      host.scrollReports.postedCount == reports && host.snapshot!.header.revision == revision,
      "the glide posted a scroll report or advanced the revision")
    strip.isLiveScrolling = false
    cards.scroll(to: CGPoint(x: -50, y: 0))
    check(cards.bounds.minX < 0, "leading overpull stopped at \(cards.bounds.minX)")
    present()
    opacity("a", 0.5)
    cards.scroll(to: CGPoint(x: 450, y: 0))
    check(cards.bounds.minX > 400, "trailing overpull stopped at \(cards.bounds.minX)")
    present()
    opacity("c", 0.5)
    let feed = (view("feed") as! SceneScrollView).contentView
    feed.scroll(to: CGPoint(x: 0, y: 50))
    present()
    opacity("row", 0.5)
    check(host.performAccessiblePress(id("grow")), "grow was refused")
    wait { host.snapshot!.node(id("row"))!.y == 150 }
    present()
    opacity("row", 1 / 3)
    feed.setFrameSize(CGSize(width: 200, height: 150))
    present()
    opacity("row", 0.2)
    // The same layout changed the card's insets to 10% and 40 points.
    sample(190, [50 / 240, 0, 0.5, 0])
    sample(260, [0.5, 0.5, 1, 0])

    let beforeChange = host.snapshot!.header.revision
    reduceMotion(true)
    followMacSwipe(host, id("swipe"), 32)
    present()
    opacity("idle", 0.3)
    opacity("drag", 0.5)
    opacity("cover", 1)
    opacity("bar", 1)
    opacity("other", 0.3)
    clip.setBoundsOrigin(CGPoint(x: 190, y: 0))
    present()
    opacity("cover", 1)
    opacity("bar", 1)
    reduceMotion(false)
    present()
    opacity("drag", 0.5)
    opacity("cover", 50 / 240)
    opacity("bar", 190 / 400)
    check(host.snapshot!.header.revision == beforeChange, "motion setting changed the revision")

    let port = view("cards") as! SceneScrollView
    cards.scroll(to: CGPoint(x: 100, y: 0))
    let paid = NSEdgeInsets(top: 0, left: 80, bottom: 0, right: 0)
    port.additionalSafeAreaInsets = paid
    port.setNavigationInsets(primary: true, creditLimit: paid, padding: paid)
    check(port.documentCredit.left == 80 && cards.contentInsets.left == 0, "missing credit")
    present()
    opacity("b", 100 / 320)
    cards.scroll(to: CGPoint(x: 160, y: 0))
    present()
    opacity("b", 0.5)
    let partial = NSEdgeInsets(top: 0, left: 40, bottom: 0, right: 0)
    port.setNavigationInsets(primary: true, creditLimit: partial, padding: paid)
    check(port.documentCredit.left == 40 && cards.contentInsets.left == 40, "missing inset")
    present()
    opacity("b", 0.5)

    let frame = (view("framed") as! SceneScrollView).contentView
    let samples: [(CGFloat, CGFloat)] = [(20, 0.25), (80, 0.5), (160, 5 / 6)]
    for (y, value) in samples {
      frame.scrollToPosition(CGPoint(x: 0, y: y))
      present()
      opacity("edge", value)
    }
    let rtl = (view("rtl") as! SceneScrollView).contentView
    for x in [350, 150] {
      rtl.scroll(to: CGPoint(x: x, y: 0))
      present()
      opacity("rtlBar", x == 350 ? 0.3 : 0.7)
      opacity("wide", x == 350 ? 0.5 : 1)
      opacity("cross", x == 350 ? 0 : 0.5)
    }
    check(!window.isKeyWindow, "window took focus")

    let observer = class_getInstanceMethod(
      SessionView.self, NSSelectorFromString("timelineMotionChanged"))!
    var callbacks = 0
    let count: @convention(block) (SessionView) -> Void = { _ in callbacks += 1 }
    let old = method_setImplementation(observer, imp_implementationWithBlock(count))
    defer { imp_removeBlock(method_setImplementation(observer, old)) }
    reduceMotion(true)
    check(callbacks == 1, "expected one motion observer")
    host.teardownForTermination()
    reduceMotion(false)
    check(callbacks == 1, "retired window still observed motion settings")
    try! JSONEncoder().encode(readings).write(to: URL(fileURLWithPath: "report.json"))
  }
}
