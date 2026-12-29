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

  func mark(_ attrs: inout [NSAttributedString.Key: Any], dark: Bool = false) {
    func colour(_ pair: Pair) -> Any {
      #if canImport(UIKit)
        return controlColour(pair.light, pair.dark)
      #else
        return packedNSColor(dark ? pair.dark : pair.light)
      #endif
    }
    if let underline { attrs[.underlineColor] = colour(underline) }
    if let through { attrs[.strikethroughColor] = colour(through) }
  }
}

func withLineInks(_ nodes: [UInt32], _ revision: Revision) -> [UInt32] {
  var count = 0
  let rows = exact_revision_text_line_inks(revision.raw, &count)
  if count == 0 { return nodes }
  return nodes + UnsafeBufferPointer(start: rows, count: count).lazy.map(\.node)
}

#if canImport(UIKit)
  @MainActor func markLineInk(
    _ attrs: inout [NSAttributedString.Key: Any], _ scene: Snapshot, _ id: UInt32
  ) {
    TextLineInk(scene, id).mark(&attrs)
  }

  private let lineInkKey = NSAttributedString.Key("ExactTextLineInk")

  @MainActor func markLineInk(
    _ attrs: inout [NSAttributedString.Key: Any]?, _ host: SessionView, _ id: UInt32
  ) {
    guard let scene = host.snapshot, attrs != nil else { return }
    let ink = TextLineInk(scene, id)
    if ink != TextLineInk() {
      ink.mark(&attrs!)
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
