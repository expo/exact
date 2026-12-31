import SwiftUI

private struct BaselineProbe: Layout {
  let width: CGFloat
  let read: (CGFloat, CGFloat, CGFloat) -> Void

  func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
    let d = subviews[0].dimensions(in: .init(width: width, height: nil))
    read(d.height, d[VerticalAlignment.firstTextBaseline], d[VerticalAlignment.lastTextBaseline])
    return .zero
  }

  func placeSubviews(
    in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) {}
}

@MainActor func checkFontLeading() {
  let words = "HHHH HHHH HHHH"
  let host = SessionView()
  let label = TypographyLabel()
  let reader = SelectableParagraph(frame: .zero, textContainer: nil)
  let worker = WorkerCoreTextMeasurer()
  host.snapshot!.words = words
  host.snapshot!.style.line_height_set = 1
  for (category, size): (UInt32, DynamicTypeSize) in [(4, .large), (8, .accessibility1)] {
    for (index, style, reference): (UInt32, UIFont.TextStyle, Font) in [
      (8, .footnote, .footnote), (5, .body, .body),
    ] {
      let traits = UITraitCollection(preferredContentSizeCategory: textSizeCategory(category)!)
      let font = UIFont.preferredFont(forTextStyle: style, compatibleWith: traits)
      let width = 4 * font.pointSize
      let run = GapRun(text: words, family: 0, size: Float(font.pointSize))
      host.font = .systemFont(ofSize: font.pointSize)
      label.font = host.font
      for loose in [false, true] {
        let key = (index + 1) << 5 | category << 1 | (loose ? 1 : 0)
        let height = Float(bitPattern: 0xa000_0000 | key << 15)
        host.snapshot!.style.line_height = height
        var compared = false
        let probe = BaselineProbe(
          width: width,
          read: { h, first, last in
            let expected = [first, (first + last) / 2, last]
            let measures = [false, true].map {
              MultilineLineHeightMain.gapMeasure(
                [run], ExactSceneMeasureParagraph(), height: height,
                worker: $0, width: Float(width), on: worker)
            }
            let frame = CGRect(x: 0, y: 0, width: width, height: CGFloat(measures[0].height))
            label.frame = frame
            host.applyTypography(label, 1, text: words)
            reader.frame = frame
            applySelectableParagraph(host, 1, reader)
            let ink = baselines(label, scale: 3)
            let selectable = baselines(reader, scale: 3)
            let pixel = 1.0 / 3 + 0.0001
            for actual in [ink, selectable] {
              MultilineLineHeightMain.check(
                actual.count == 3 && zip(expected, actual).allSatisfy { abs($0 - $1) <= pixel },
                "\(style) at \(size), loose \(loose), expected \(expected), drew \(actual)")
            }
            for m in measures {
              MultilineLineHeightMain.check(
                abs(CGFloat(m.baseline) - first) <= pixel && abs(CGFloat(m.height) - h) <= pixel,
                "\(style) at \(size), loose \(loose), expected \(first) in \(h), measured \(m)")
            }
            compared = true
          }
        ) {
          Text(words).font(reference.leading(loose ? .loose : .tight))
        }
        let view = probe.dynamicTypeSize(size).environment(\.displayScale, 3)
        _ = UIHostingController(rootView: view).sizeThatFits(in: CGSize(width: width, height: 500))
        MultilineLineHeightMain.check(compared, "missing reference baselines")
      }
    }
  }
}
