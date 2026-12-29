import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, let page = host.layer else {
      fatalError("missing photo window")
    }
    window.alphaValue = 0
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    func wait(_ message: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(5)
      while !ready() {
        if Date() > deadline {
          let frames = pictures(page.presentation()!).map {
            "\($0.frame) under \(String(describing: $0.superlayer?.frame))"
          }
          fatalError(
            "\(message), saw \(frames), root \(page.presentation()!.sublayers?.map { $0.frame } ?? [])"
          )
        }
        RunLoop.main.run(mode: .default, before: deadline)
        CATransaction.flush()
      }
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func image(_ name: String) -> SceneImageView? {
      find(name).flatMap { host.views[$0] as? SceneImageView }
    }
    wait("thumbnail") { image("thumb")?.currentImage != nil }
    var root = page
    while let parent = root.superlayer { root = parent }
    root.speed = 0
    root.timeOffset = 100
    CATransaction.flush()
    func press(_ name: String) {
      precondition(host.performAccessiblePress(find("toggle")!))
      wait(name) { image(name) != nil }
      window.displayIfNeeded()
      CATransaction.flush()
    }
    func pictures(_ layer: CALayer) -> [CALayer] {
      if layer.isHidden || layer.opacity == 0 { return [] }
      if let contents = layer.contents, CFGetTypeID(contents as CFTypeRef) == CGImage.typeID,
        (contents as! CGImage).width == 40
      {
        return [layer]
      }
      return (layer.sublayers ?? []).flatMap(pictures)
    }
    // An offscreen window has no display ticks. Advance the same callback
    // at the time of the paused layer tree and read the presented pixels.
    func advance(_ name: String, _ seconds: Double) {
      root.timeOffset += seconds
      PictureFlight.on(image(name)!.layer!)?.step()
      CATransaction.flush()
    }
    func check(_ width: CGFloat, _ crop: CGFloat, _ x: CGFloat, _ opacity: Float, _ radius: CGFloat)
    {
      wait("one picture in a \(width) pt box with \(crop) pt of content") {
        let drawn = pictures(page.presentation()!)
        guard drawn.count == 1, let box = drawn[0].superlayer else { return false }
        return abs(box.bounds.width - width) < 0.5 && abs(drawn[0].bounds.width - crop) < 0.5
          && abs(box.frame.minX - x) < 1
          && abs(box.opacity - opacity) < 0.01 && abs(box.cornerRadius - radius) < 0.5
          && abs(drawn[0].bounds.height - crop / 2) < 0.5
      }
    }
    press("large")
    if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion { return }
    advance("large", 0.5)
    check(160, 180, 60, 0.75, 8)
    let shade = host.views[find("shade")!]!.layer!
    let moving = pictures(page.presentation()!).first!.superlayer!
    precondition(shade.zPosition > 1 && moving.zPosition > shade.zPosition)
    precondition(host.views[find("toggle")!]!.isAccessibilityElement())
    press("thumb")
    check(160, 180, 60, 0.75, 8)
    advance("thumb", 0.5)
    check(120, 165, 30, 0.625, 12)
    press("large")
    check(120, 165, 30, 0.625, 12)
    advance("large", 1)
    wait("landing") {
      pictures(page.presentation()!).count == 1
        && image("large")?.layer?.presentation()?.opacity == 1
    }
    press("thumb")
    advance("thumb", 1)
    for offset in [-10, -100] {
      image("thumb")!.setFrameOrigin(CGPoint(x: offset, y: 0))
      press("large")
      advance("large", 0.5)
      let large = image("large")!.layer!.presentation()!
      precondition(abs(large.opacity - 0.5) < 0.01 && large.bounds.width == 240)
      press("thumb")
      advance("thumb", 1)
    }

    let scene = host.snapshot!
    func place(_ name: String = "photo") -> SharedPlace {
      SharedPlace.holders(host, scene, presented: false)[name]!
    }
    let thumb = image("thumb")!
    let layer = thumb.layer!
    var timing = ExactSceneTransitionTiming()
    timing.duration = 1
    // Converting a flush edge between two views can lose a fraction of a pixel.
    thumb.setFrameOrigin(CGPoint(x: -0.00001, y: 0))
    precondition(!place().cut)
    thumb.setFrameOrigin(.zero)
    let move = capturePicture(host, scene, place())!
    thumb.setFrameOrigin(CGPoint(x: -10, y: 0))
    thumb.alphaValue = 0.6
    move(place(), timing)
    CATransaction.flush()
    advance("thumb", 0.5)
    precondition(abs(layer.presentation()!.opacity - 0.3) < 0.01)
    MacTransitions.reset(thumb)
    CATransaction.flush()
    precondition(abs(layer.presentation()!.opacity - 0.6) < 0.01)
    thumb.alphaValue = 1
    thumb.setFrameOrigin(.zero)

    // A fresh loader posts its result on the main queue. Land before yielding to it.
    let pending = image("pending")!
    let loader = MacImageLoader()
    for file in ["assets/sender.png", "assets/missing.png"] {
      let start = capturePicture(host, scene, place())!
      var sizes = [CGSize?]()
      pending.configure(
        source: file, kind: 1, fit: 5, tint: nil, label: "", scale: 1, loader: loader
      ) {
        sizes.append($0)
      }
      thumb.isHidden = true
      start(place("pending"), timing)
      advance("pending", 0.5)
      precondition(pictures(page.presentation()!).count == 1)
      advance("pending", 0.51)
      let borrowed = pictures(pending.layer!.presentation()!)
      precondition(sizes.isEmpty && borrowed.count == 1)
      precondition(borrowed[0].bounds.size == CGSize(width: 20, height: 10))
      wait("image completion") { !loader.hasPendingLoads }
      let success = file == "assets/sender.png"
      precondition(sizes == [success ? CGSize(width: 40, height: 20) : nil])
      precondition(pictures(pending.layer!).count == (success ? 1 : 0))
      thumb.isHidden = false
    }

    move(place(), timing)
    CATransaction.flush()
    advance("thumb", 0.5)
    precondition(layer.presentation()!.opacity == 0)
    let id = find("thumb")!
    let row = host.detachMacRecycledViews([(id, find("pending")!)])
    CATransaction.flush()
    precondition(row.first?.view === thumb && layer.presentation()!.opacity == 1)
    precondition(pictures(page.presentation()!).isEmpty)
  }
}
