extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let host = sessionView!
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func wait(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        precondition(Date() < deadline, "border update timed out")
        RunLoop.main.run(mode: .default, before: deadline)
      }
      window!.layoutIfNeeded()
      window!.displayIfNeeded()
    }
    wait { id("next") != nil }
    func edges(_ name: String) -> [Int] {
      let box = host.views[id(name)!] as! SceneBoxView
      box.displayIfNeeded()
      let layer = box.paintSurface.layer!
      let (w, h) = (Int(layer.bounds.width), Int(layer.bounds.height))
      let ctx = CGContext(
        data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w,
        space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)!
      ctx.setFillColor(gray: 1, alpha: 1)
      ctx.fill(layer.bounds)
      layer.render(in: ctx)
      let pixels = ctx.data!.assumingMemoryBound(to: UInt8.self)
      func changes(_ count: Int, _ index: (Int) -> Int) -> Int {
        guard count > 28 else { return 0 }
        var runs = 0
        for i in 15..<(count - 14) {
          if (pixels[index(i)] < 128) != (pixels[index(i - 1)] < 128) { runs += 1 }
        }
        return runs
      }
      let result = [
        changes(w) { $0 + w }, changes(w) { $0 + w * (h - 2) },
        changes(h) { $0 * w + 1 }, changes(h) { $0 * w + w - 2 },
      ]
      if name != "line" {
        // A rounded corner leaves the tip empty and carries ink through the arc.
        precondition(pixels[0] > 240)
        precondition((2..<10).contains { y in (2..<10).contains { x in pixels[y * w + x] < 128 } })
        if result == [0, 0, 0, 0] {
          precondition(pixels[w + w / 2] < 128)
        }
      }
      NSLog("border transitions %@ %dx%d %@", name, w, h, result.description)
      return result
    }
    func dashed(_ counts: [Int]) -> Bool {
      counts[0] > 40 && counts[1] > 40 && counts[2] >= 4 && counts[3] >= 4
    }
    let seed = edges("seed")
    let first = edges("ring")
    let line = edges("line").max()!
    precondition(seed == [0, 0, 0, 0] && dashed(first) && line > 40)
    func advance() {
      let ring = id("ring")!
      func style() -> UInt32 {
        let row: ExactSceneBorderPattern? = host.snapshot?.row(ring, .borderpattern)
        return row?.patterns ?? 0
      }
      let before = style()
      precondition(host.performAccessiblePress(id("next")!))
      wait { style() != before }
    }
    advance()
    let dots = edges("ring")
    precondition(zip(dots, first).allSatisfy { $0 > $1 * 2 })
    precondition(edges("line").max()! > line + 10)
    advance()
    precondition(edges("ring") == seed)
  }
}
