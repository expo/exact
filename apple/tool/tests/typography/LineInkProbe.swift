import UIKit

// The probe changes only a line's colour. Neither its text nor its typography changes.
extension SessionView {
  func dynamicColor(_ light: UInt32, _ dark: UInt32) -> UIColor {
    UIColor { traits in
      switch traits.userInterfaceStyle == .dark ? dark : light {
      case 0x00ff_00ff: return .green
      case 0xff00_00ff: return .red
      case 0x0000_ffff: return .blue
      default: return .black
      }
    }
  }
}

extension Snapshot {
  var raw: Snapshot { self }
}

extension Revision {
  var raw: Revision { self }
}

struct ExactTextLineInk {
  let node: UInt32
  let lines: UInt32 = 1
  let underline_light, underline_dark: UInt32
  let through_light: UInt32 = 0
  let through_dark: UInt32 = 0
}

func exact_revision_text_line_inks(
  _: Revision, _: inout Int
) -> UnsafePointer<ExactTextLineInk>? { nil }

struct LineRow { let pointee: ExactTextLineInk }

func exact_snapshot_text_line_ink(
  _ scene: Snapshot, _ id: UInt32
) -> LineRow? {
  guard let pair = scene.colours[id] else { return nil }
  return LineRow(
    pointee: ExactTextLineInk(node: id, underline_light: pair.light, underline_dark: pair.dark))
}

@main struct LineInkProbe {
  @MainActor static func main() {
    let host = SessionView()
    let scene = Snapshot()
    host.snapshot = scene
    scene.styles[1] = ExactSceneTextStyle(decoration: 1)
    let label = PlainTypographyLabel()
    func show(_ id: UInt32) -> UIColor? {
      host.applyTypography(label, id, text: "Sale")
      let attributes = label.attributedText!.attributes(at: 0, effectiveRange: nil)
      precondition(attributes[.underlineStyle] != nil)
      return attributes[.underlineColor] as? UIColor
    }
    scene.colours[1] = ExactSceneTextColour(light: 0x00ff_00ff, dark: 0x0000_ffff)
    let light = UITraitCollection(userInterfaceStyle: .light)
    let dark = UITraitCollection(userInterfaceStyle: .dark)
    let initial = show(1)!
    precondition(initial.resolvedColor(with: light) == .green)
    precondition(initial.resolvedColor(with: dark) == .blue)
    scene.colours[1]?.light = 0xff00_00ff
    precondition(show(1)?.resolvedColor(with: light) == .red)
    scene.colours[1] = nil
    precondition(show(1) == nil)
  }
}
