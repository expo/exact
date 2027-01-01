extension Snapshot {
  var raw: Int { 0 }
  func subtree(_ roots: [UInt32]) -> [UInt32] {
    roots + roots.flatMap { subtree(children($0)) }
  }
  func displayNone(_: UInt32) -> Bool { false }
  func text(_: UInt32) -> String { "A" }
}

typealias PlatformLabel = UILabel
typealias Revision = Snapshot
func exact_revision_platform_paint(
  _: Int, _: UnsafeMutableRawPointer, _: (UnsafeMutableRawPointer?, UInt32) -> Void
) {}
func stringBytes(_ read: (Int) -> String) -> String { read(0) }
func exact_snapshot_platform_paint(_: Int, _ node: UInt32, _ ink: Bool, _: Int) -> String {
  if ink && node == 12 { return "tintColor" }
  return ink && (9...11).contains(node) ? "named:dot" : ""
}

func exact_snapshot_detail_platform_paint(_: Int, _ id: UInt32, _ lines: Bool, _: Int) -> String {
  switch (id, lines) {
  case (11, true), (13, true), (15, true): return "named:line\0"
  case (17, true): return "tintColor\0"
  case (18, false): return "tintColor"
  default: return ""
  }
}

@MainActor func paragraphOwner(_ host: SessionView, _ id: UInt32) -> Bool {
  host.snapshot?.firstChild(id) != nil
}

@MainActor func applySelectableParagraph(_ host: SessionView, _ id: UInt32, _ view: UIView) {
  if id == 17 { host.applyLabel(view.subviews[0] as! UILabel, id) }
}

@MainActor func syncGradient(_ host: SessionView, _ id: UInt32, _ scene: Snapshot) {
  if id == 18 {
    host.views[id]?.backgroundColor = host.lineColour(id, "tintColor")
  }
}

func backdropColour(_: String) -> UIColor? {
  UIColor { $0.accessibilityContrast == .high ? .green : .blue }
}

@MainActor func unchangedLines(_ host: SessionView, _ id: UInt32, _ label: UILabel) -> Bool {
  if id == 19 { label.tag += 1 }
  guard id == 11 else { return true }
  let ink = label.attributedText?.attribute(.underlineColor, at: 0, effectiveRange: nil) as? UIColor
  return ink == host.lineColour(id)
}

extension SessionView {
  var needsAppearanceRefresh: Bool {
    get { false }
    set {}
  }
  var session: UnsafeMutableRawPointer? { nil }
  func take() {}
  func lineColour(_ id: UInt32, _ name: String? = nil) -> UIColor {
    let node = snapshot!.firstChild(id) ?? id
    let pair =
      name.map { resolvedPaint(self, snapshot!, node, $0)! }
      ?? platformLines(self, snapshot!, node)[0]!
    return packedColour(pair.0, pair.1)
  }
  func applyLabel(_ label: UILabel, _ id: UInt32) {
    label.attributedText = NSAttributedString(
      string: "A", attributes: [.underlineColor: lineColour(id)])
  }
  func controlFace(_ id: UInt32) {
    if id == 20 {
      views[id]!.tag += 1
      return
    }
    (views[id] as? UIButton)?.setAttributedTitle(
      NSAttributedString(string: "A", attributes: [.underlineColor: lineColour(id)]), for: .normal)
  }
  func glyphTextFace(_ id: UInt32) { syncGlyphTextFace(id) }
  func bringTier2OverlayToFront() {}
}

extension GlyphTextView {
  func platformInks() -> ([Int], UInt32) {
    (SystemBackground.rgba(inkColor), inlineInks[0].light)
  }

  func colours(_ dark: Bool) -> (UIColor, UIColor) {
    let fill = highlights[0]
    let ink = inlineInks[0]
    return (Self.rgba(dark ? fill.dark : fill.light), Self.rgba(dark ? ink.dark : ink.light))
  }
}

extension UIBarButtonItem {
  var colours: (UIColor, UIColor) {
    let face = (objc_getAssociatedObject(self, BarBadge.key) as! BarBadge).face
    return (face.fill, face.ink)
  }
}

func exact_snapshot_side_text(_: Int, _: UInt32, _: UInt64, _: Int) -> String { "" }
func exact_session_font_ref(_: UnsafeMutableRawPointer, _: UInt32, _: UInt32) -> UnsafeRawPointer? {
  nil
}
func exact_session_tier2_invalidate_env(_: UnsafeMutableRawPointer) {}

func systemBackground(_ light: UInt32, _ dark: UInt32) -> UIColor? {
  switch (light, dark) {
  case (0xff38_3cff, 0xff42_45ff): return .systemRed
  case (0x3c3c_4399, 0xebeb_f599): return .secondaryLabel
  default: return nil
  }
}

@main @MainActor struct SystemBackground {
  static func rgba(_ colour: UIColor) -> [Int] {
    var (r, g, b, a) = (CGFloat(0), CGFloat(0), CGFloat(0), CGFloat(0))
    precondition(colour.getRed(&r, green: &g, blue: &b, alpha: &a))
    return [r, g, b, a].map { Int(($0 * 255).rounded()) }
  }

  static func main() {
    let host = SessionView(frame: CGRect(x: 0, y: 0, width: 300, height: 300))
    let scene = host.snapshot!
    let red: (UInt32, UInt32) = (0xff38_3cff, 0xff42_45ff)
    // A box takes the paint directly, or a layer of its own with a border.
    let rows: [(UInt32, (UInt32, UInt32), Float)] = [
      (1, red, 0), (2, red, 2), (3, (0x3c3c_4399, 0xebeb_f599), 0),
      (4, (0xff38_3cff, 0xff42_46ff), 0),
    ]
    for (id, (light, dark), border) in rows {
      let box = SceneBox(frame: CGRect(x: 0, y: 0, width: 120, height: 40))
      (box.host, box.tag) = (host, Int(id))
      host.views[id] = box
      host.addSubview(box)
      var node = ExactSceneNode()
      (node.node, node.width, node.height) = (id, 120, 40)
      scene.nodes[id] = node
      var paint = ExactScenePaint()
      (paint.background_light, paint.background_dark) = (light, dark)
      (paint.top, paint.top_light, paint.top_dark) = (border, red.0, red.1)
      scene.paints[id] = paint
    }
    let badge = UIBarButtonItem()
    host.projectedBarItems[6] = badge
    let initial = UILabel()
    initial.text = "A"
    host.views[5] = initial
    scene.nodes[1]!.kind = SceneKind.box.rawValue
    var text = ExactSceneNode()
    (text.node, text.kind) = (5, SceneKind.text.rawValue)
    scene.nodes[5] = text
    var ink = ExactSceneTextColour()
    (ink.light, ink.dark) = (0x3c3c_4399, 0xebeb_f599)
    scene.inks[5] = ink
    scene.childIDs = [6: [1], 1: [5], 7: [8]]
    text.node = 8
    scene.nodes[8] = text
    scene.inks[8] = ink
    scene.paints[8] = scene.paints[1]
    let glyph = GlyphTextView(frame: host.bounds)
    glyph.tag = 7
    host.views[7] = glyph
    host.addSubview(glyph)
    host.syncGlyphTextFace(7)
    host.style(5)
    var reds = Set<[Int]>()
    for style in [UIUserInterfaceStyle.light, .dark, .light] {
      for contrast in [UIAccessibilityContrast.normal, .high, .normal] {
        host.traitOverrides.userInterfaceStyle = style
        host.traitOverrides.accessibilityContrast = contrast
        host.traitOverrides.userInterfaceLevel = .elevated
        host.updateTraitsIfNeeded()
        glyph.updateTraitsIfNeeded()
        host.refreshStyles()
        let traits = host.traitCollection.modifyingTraits { $0.userInterfaceLevel = .base }
        func shown(_ id: UInt32) -> [Int] {
          let layer = host.layers[id]?.backgroundColor.map { UIColor(cgColor: $0) }
          let colour = layer ?? host.views[id]!.backgroundColor!
          return rgba(colour.resolvedColor(with: host.traitCollection))
        }
        precondition(host.layers[2] != nil && host.layers[1] == nil)
        let (dark, high) = (style == .dark, contrast == .high)
        let pair = dark ? [255, 66, 69, 255] : [255, 56, 60, 255]
        let red = high ? rgba(UIColor.systemRed.resolvedColor(with: traits)) : pair
        precondition(shown(1) == red && shown(2) == red, "\(shown(1)) \(shown(2)) \(red)")
        let quiet = dark ? [235, 235, 245, 153] : [60, 60, 67, 153]
        let label = high ? rgba(UIColor.secondaryLabel.resolvedColor(with: traits)) : quiet
        let face = badge.colours
        precondition(rgba(face.0) == red && rgba(face.1) == label, "stale badge")
        let run = glyph.colours(dark)
        precondition(rgba(run.0) == red && rgba(run.1) == label, "stale run")
        precondition(rgba(host.labelInk(ink).resolvedColor(with: traits)) == label)
        precondition(rgba(host.packedColour(0xff38_3cff, 0xff42_45ff, in: traits)) == red)
        precondition(shown(3) == label, "\(shown(3)) \(label)")
        precondition(shown(4) == (dark ? [255, 66, 70, 255] : pair), "\(shown(4))")
        let edge = host.layers[2]!.sublayers!.first!.backgroundColor!
        precondition(rgba(UIColor(cgColor: edge)) == red)
        reds.insert(red)
      }
    }
    precondition(reds.count == 4)

    // The label has its own contrast. The shaped paragraph has a colour on both
    // its root and a child, all with the same ordinary fallback.
    let scoped = UILabel()
    host.views[9] = scoped
    host.addSubview(scoped)
    scoped.traitOverrides.accessibilityContrast = .high
    scoped.updateTraitsIfNeeded()
    for id: UInt32 in [9, 10, 11] {
      text.node = id
      scene.nodes[id] = text
      ink.node = id
      scene.inks[id] = ink
    }
    scene.childIDs[10] = [11]
    let named = GlyphTextView(frame: host.bounds)
    host.views[10] = named
    host.style(9)
    host.syncGlyphTextFace(10)
    let label = rgba(scoped.textColor.resolvedColor(with: scoped.traitCollection))
    let (root, child) = named.platformInks()
    precondition(
      label == rgba(.green) && root == rgba(.blue) && child == 0x0000_ffff,
      "platform ink \(label) \(root) \(child)")
    let link = TextControl()
    host.views[11] = link
    host.addSubview(link)
    scene.extra[11] = [.href: ExactSceneHref()]
    link.apply(host, 11)
    precondition(rgba(link.label.textColor) == rgba(.blue), "link ink")
    let button = UIButton()
    host.views[13] = button
    host.addSubview(button)
    host.controlFace(13)
    func lines(_ expected: UIColor) {
      let titles = [link.label.attributedText, button.attributedTitle(for: .normal)]
      for title in titles {
        let line = title?.attribute(.underlineColor, at: 0, effectiveRange: nil) as? UIColor
        precondition(line.map(rgba) == rgba(expected), "stale underline")
      }
    }
    lines(.blue)
    button.traitOverrides.accessibilityContrast = .high
    button.updateTraitsIfNeeded()
    link.traitOverrides.accessibilityContrast = .high
    link.updateTraitsIfNeeded()
    host.refreshStyles()
    precondition(rgba(link.label.textColor) == rgba(.green), "link contrast")
    lines(.green)

    let nested = TextControl()
    host.views[14] = nested
    host.addSubview(nested)
    scene.childIDs[14] = [15]
    host.views[15] = nested.label
    nested.apply(host, 14)
    nested.traitOverrides.accessibilityContrast = .high
    nested.updateTraitsIfNeeded()
    nested.label.updateTraitsIfNeeded()
    let plain = UILabel()
    let unlined = UIButton()
    host.views[19] = plain
    host.views[20] = unlined
    host.refreshStyles()
    func underline(_ label: UILabel) -> [Int]? {
      let line = label.attributedText?.attribute(.underlineColor, at: 0, effectiveRange: nil)
      return (line as? UIColor).map(rgba)
    }
    precondition(underline(nested.label) == rgba(.green), "stale link run")
    precondition(plain.tag == 0, "checked an unlined label")
    precondition(unlined.tag == 0, "rebuilt an unlined button")

    let line = UILabel()
    let ramp = SceneBox()
    scene.childIDs[16] = [17, 18]
    host.views[17] = UIView()
    host.views[17]!.addSubview(line)
    host.views[18] = ramp
    text.node = 17
    scene.nodes[17] = text
    var box = ExactSceneNode()
    (box.node, box.kind) = (18, SceneKind.box.rawValue)
    scene.nodes[18] = box
    for accent: UInt32 in [0xff00_00ff, 0x00ff_00ff] {
      var scope = ExactSceneColourScope()
      scope.accent = SceneScopeAccent.rgba.rawValue
      (scope.light, scope.dark) = (accent, accent)
      scene.extra[16] = [.colourscope: scope]
      refreshPlatformTint(host, scene, [16])
      let expected = rgba(host.packedColour(accent, accent))
      precondition(underline(line) == expected, "stale line tint")
      precondition(ramp.backgroundColor.map(rgba) == expected, "stale stop tint")
    }

    let tinted = UILabel()
    host.addSubview(tinted)
    host.views[12] = tinted
    host.tintColor = .red
    tinted.tintColor = .purple
    text.node = 12
    ink.node = 12
    scene.nodes[12] = text
    scene.inks[12] = ink
    host.style(12)
    precondition(rgba(tinted.textColor) == rgba(.purple), "view tint")
    tinted.tintColor = nil
    host.refreshStyles()
    precondition(rgba(tinted.textColor) == rgba(.red), "inherited tint")
  }
}
