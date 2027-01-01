extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("no window") }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func rgb(_ colour: NSColor) -> UInt32 {
      let c = colour.usingColorSpace(.sRGB)!
      func byte(_ v: CGFloat) -> UInt32 { UInt32((255 * min(1, max(0, v))).rounded()) }
      return byte(c.redComponent) << 16 | byte(c.greenComponent) << 8 | byte(c.blueComponent)
    }
    func ink(_ name: String, at offset: Int = 0) -> UInt32 {
      let text = host.views[id(name)] as! SceneTextView
      let string = text.readerText(text.label!)
      return rgb(string.attribute(.foregroundColor, at: offset, effectiveRange: nil) as! NSColor)
    }
    func fill(_ name: String, dark: Bool) -> UInt32 {
      let paint = (host.views[id(name)] as! SceneBoxView).paint!
      return (dark ? paint.background_dark : paint.background_light) >> 8
    }
    // The backing bitmap contains the glyphs. The layer paints the background separately.
    func glyphInks(_ view: NSView) -> Set<UInt32> {
      view.updateLayer()
      let image = view.layer!.contents as! CGImage
      let (w, h) = (image.width, image.height)
      let context = CGContext(
        data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
      context.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
      let pixels = context.data!.assumingMemoryBound(to: UInt32.self)
      var colours = Set<UInt32>()
      for i in 0..<(w * h) {
        let rgba = UInt32(bigEndian: pixels[i])
        if rgba & 255 == 255 { colours.insert(rgba >> 8) }
      }
      return colours
    }
    // Converting through the window's colour space can round a channel.
    func near(_ a: UInt32, _ b: UInt32) -> Bool {
      [0, 8, 16].allSatisfy { abs(Int(a >> $0 & 255) - Int(b >> $0 & 255)) <= 2 }
    }
    var mismatches = [String]()
    func gradient(_ name: String, _ first: UInt32, _ last: UInt32, radial: Bool = false) {
      let box = host.views[id(name)]!
      box.updateLayer()
      let layer = NativeGradient.current(box)!.layer
      let context = CGContext(
        data: nil, width: 120, height: 40, bitsPerComponent: 8, bytesPerRow: 480,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
      layer.render(in: context)
      let pixels = context.data!.assumingMemoryBound(to: UInt32.self)
      for (x, expected) in [(radial ? 60 : 5, first), (115, last)] {
        let actual = UInt32(bigEndian: pixels[20 * 120 + x]) >> 8
        if !near(actual, expected) {
          mismatches.append("\(name) at \(x) got \(actual), expected \(expected)")
        }
      }
    }
    for swap in [false, true] {
      if swap {
        guard host.performAccessiblePress(id("flip")) else { fatalError("press") }
      }
      let revision = host.snapshot!.header.revision
      for name in [
        NSAppearance.Name.aqua, .darkAqua, .accessibilityHighContrastAqua,
        .accessibilityHighContrastDarkAqua,
      ] {
        let appearance = NSAppearance(named: name)!
        window.appearance = appearance
        NotificationCenter.default.post(
          name: NSColor.systemColorsDidChangeNotification, object: nil)
        window.layoutIfNeeded()
        appearance.performAsCurrentDrawingAppearance {
          let dark = macAppearanceIsDark(appearance)
          let teal = rgb(.systemTeal)
          let orange = rgb(.systemOrange)
          gradient("single", teal, 0xffffff)
          gradient("double", swap ? orange : teal, swap ? teal : orange)
          gradient("circle", teal, 0xffffff, radial: true)
          gradient("pair", teal, orange, radial: true)
          gradient("flat", orange, orange, radial: true)
          let accent = host.views[id("accent")]!
          accent.updateLayer()
          let colours = NativeGradient.current(accent)!.layer.colors as! [CGColor]
          for stop in colours {
            if !near(rgb(NSColor(cgColor: stop)!), rgb(.controlAccentColor)) {
              mismatches.append("accent fade")
            }
          }
          let under = host.views[id("under")]!
          let expected = swap ? teal : orange
          if isMacGlyphTextView(under) {
            let colours = glyphInks(under)
            if !colours.contains(where: { near($0, expected) }) {
              mismatches.append("shaped underline in \(name) got \(colours), expected \(expected)")
            }
          } else {
            let view = under as! SceneTextView
            let value = view.readerText(view.label!).attribute(
              .underlineColor, at: 0, effectiveRange: nil)
            if (value as? NSColor).map(rgb) != expected { mismatches.append("underline") }
          }
          let direct = host.views[id("direct")]!
          if isMacGlyphTextView(direct) {
            let title = glyphInks(direct)
            let runs = glyphInks(host.views[id("runs")]!)
            let background = rgb(NSColor(cgColor: direct.layer!.backgroundColor!)!)
            if !title.contains(where: { near($0, teal) }) || background != orange {
              mismatches.append(
                "shaped text \(title) on \(background), expected \(teal) on \(orange)")
            }
            if !runs.contains(where: { near($0, orange) })
              || runs.contains(where: { near($0, teal) }) == swap
            {
              mismatches.append("shaped runs \(runs), swapped \(swap)")
            }
          } else {
            if ink("runs") != (swap ? orange : teal) { mismatches.append("inherited run") }
            if ink("runs", at: 7) != orange { mismatches.append("explicit run") }
            precondition(ink("direct") == teal)
            precondition(ink("ink") == (swap ? orange : teal))
          }
          precondition(fill("fill", dark: dark) == (swap ? teal : orange))
          precondition(fill("fixed", dark: dark) == 0xff00ff)
          precondition(host.snapshot!.header.revision == revision)
        }
      }
    }
    let box = host.views[id("fill")] as! SceneBoxView
    // AppKit itself can mark the layer dirty. Only the session restores its paint.
    box.paint!.background_light = 0
    NotificationCenter.default.post(name: NSColor.systemColorsDidChangeNotification, object: nil)
    precondition(box.paint!.background_light != 0)
    host.retireWindow()
    box.paint!.background_light = 0
    NotificationCenter.default.post(name: NSColor.systemColorsDidChangeNotification, object: nil)
    if box.paint!.background_light != 0 { mismatches.append("retired window") }
    if !mismatches.isEmpty {
      FileHandle.standardError.write(Data(mismatches.joined(separator: ", ").utf8))
      exit(1)
    }
  }
}
