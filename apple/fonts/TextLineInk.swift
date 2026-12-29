#if canImport(UIKit)
  import UIKit
#else
  import AppKit
#endif

struct TextLineInk: Hashable {
  private struct Pair: Hashable {
    let light, dark: UInt32
  }

  private var underline: Pair?
  private var through: Pair?

  init() {}

  init(_ scene: Snapshot, _ id: UInt32) {
    guard let row = exact_snapshot_text_line_ink(scene.raw, id)?.pointee else { return }
    if row.lines & 1 != 0 { underline = Pair(light: row.underline_light, dark: row.underline_dark) }
    if row.lines & 2 != 0 { through = Pair(light: row.through_light, dark: row.through_dark) }
  }

  fileprivate func mark(
    _ attrs: inout [NSAttributedString.Key: Any], colour: (UInt32, UInt32) -> Any
  ) {
    if let underline { attrs[.underlineColor] = colour(underline.light, underline.dark) }
    if let through { attrs[.strikethroughColor] = colour(through.light, through.dark) }
  }

  #if canImport(UIKit)
    @MainActor fileprivate func markTitle(
      _ host: SessionView, _ config: inout UIButton.Configuration
    ) {
      let under = underline.map { host.dynamicColor($0.light, $0.dark) }
      let strike = through.map { host.dynamicColor($0.light, $0.dark) }
      let prior = config.titleTextAttributesTransformer
      config.titleTextAttributesTransformer = .init { incoming in
        var out = prior?(incoming) ?? incoming
        if let under { out.uiKit.underlineColor = under }
        if let strike { out.uiKit.strikethroughColor = strike }
        return out
      }
    }
  #else
    var changesWithAppearance: Bool {
      underline?.light != underline?.dark || through?.light != through?.dark
    }

    func mark(_ attrs: inout [NSAttributedString.Key: Any], dark: Bool) {
      mark(&attrs) { packedNSColor(dark ? $1 : $0) }
    }
  #endif
}

func withLineInks(_ nodes: [UInt32], _ revision: Revision) -> [UInt32] {
  var count = 0
  let rows = exact_revision_text_line_inks(revision.raw, &count)
  if count == 0 { return nodes }
  return nodes + UnsafeBufferPointer(start: rows, count: count).lazy.map(\.node)
}

#if canImport(UIKit)
  @MainActor func markLineInk(
    _ attrs: inout [NSAttributedString.Key: Any], _ host: SessionView, _ id: UInt32
  ) {
    if let scene = host.snapshot { TextLineInk(scene, id).mark(&attrs, colour: host.dynamicColor) }
  }

  @MainActor func buttonLines(_ scene: Snapshot, _ id: UInt32, _ key: inout AnyHashable?)
    -> (@MainActor (SessionView, inout UIButton.Configuration) -> Void)?
  {
    let ink = TextLineInk(scene, id)
    guard ink != TextLineInk() else { return nil }
    key = [key, ink]
    return ink.markTitle
  }

  private let lineInkKey = NSAttributedString.Key("ExactTextLineInk")

  @MainActor func markLineInk(
    _ attrs: inout [NSAttributedString.Key: Any]?, _ host: SessionView, _ id: UInt32
  ) {
    guard let scene = host.snapshot, attrs != nil else { return }
    let ink = TextLineInk(scene, id)
    if ink != TextLineInk() {
      ink.mark(&attrs!, colour: host.dynamicColor)
      attrs?[lineInkKey] = ink
    }
  }

  // A change to a line alone leaves the font, string and decoration bits unchanged.
  @MainActor func keepsLineInk(_ host: SessionView, _ id: UInt32, _ label: UILabel) -> Bool {
    guard let scene = host.snapshot, let text = label.attributedText, text.length > 0 else {
      return true
    }
    let shown = text.attribute(lineInkKey, at: 0, effectiveRange: nil) as? TextLineInk
    return (shown ?? TextLineInk()) == TextLineInk(scene, id)
  }
#endif
