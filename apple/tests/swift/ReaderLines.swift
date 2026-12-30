// Chromium, Arial at 40 and 80 px. A zero-height inline block marks each baseline.
// At 40 px the descent of a pill would add 0.48 pt to the line if left unrounded on macOS.
// Only the first H of each line is sampled so the attachment cannot supply its ink.
#if canImport(UIKit)
  import UIKit

  extension SessionView {
    func labelInk(_: ExactSceneTextColour?) -> UIColor { .black }
  }
#else
  import AppKit

  final class SessionView {}
  struct ExactSceneFieldInsets {
    var left, right, bottom, top: Float
  }
  struct Snapshot {
    func row(_: UInt32, _: SceneTable) -> ExactSceneFieldInsets? { nil }
  }
  enum SceneTable: UInt32 { case markdownruns, fieldinsets }
  struct ExactSceneMeasureRun { var text_offset: UInt32 }
#endif

extension Snapshot { var raw: Int { fatalError() } }
func stringBytes(_ read: (Int) -> Int) -> String { fatalError() }
func exact_snapshot_side_text(_: Int, _: UInt32, _: UInt64, _: Int) -> Int { fatalError() }
func readsRightToLeft(_: AtomView) -> Bool { false }
func redrawAtoms(_: AtomView) { fatalError() }
func atomColour(_: UInt32) -> AtomColor { fatalError() }
extension AtomPill {
  func image(_: CGSize, _: AtomColor?) -> AtomImage? { nil }
}
extension AtomImage {
  func paint(_: CGRect, rtl: Bool) { fatalError() }
}
extension SessionView {
  func atomSymbol(_: String, _: CGFloat, _: AtomFont, _: AtomColor) -> AtomImage? { fatalError() }
  func loadAtomPicture(_: AtomPaint, _: CGFloat, _: CGFloat, _: (AtomImage?) -> Void) {
    fatalError()
  }
}

@MainActor private func baselines(_ view: AtomView) -> [CGFloat] {
  #if canImport(UIKit)
    view.layoutIfNeeded()
    let format = UIGraphicsImageRendererFormat()
    (format.scale, format.preferredRange) = (2, .standard)
    let image = UIGraphicsImageRenderer(size: view.bounds.size, format: format).image {
      view.layer.render(in: $0.cgContext)
    }.cgImage!
  #else
    let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
    view.cacheDisplay(in: view.bounds, to: bitmap)
    let image = bitmap.cgImage!
  #endif
  let scale = CGFloat(image.height) / view.bounds.height
  let bytes = [UInt8](image.dataProvider!.data! as Data)
  var (edges, inside) = ([CGFloat](), false)
  for y in 0..<image.height {
    let ink = (0..<Int(20 * scale)).contains { bytes[y * image.bytesPerRow + 4 * $0 + 3] >= 128 }
    if inside && !ink { edges.append(CGFloat(y) / scale) }
    inside = ink
  }
  return edges
}

@MainActor func checkReaderLines() {
  let font = AtomFont(name: "ArialMT", size: 40)!
  let large = AtomFont(name: "ArialMT", size: 80)!
  #if canImport(UIKit)
    let host = SessionView()
    host.font = font
    let white = SceneKernelWhiteSpace.preline.rawValue
    host.snapshot!.style.whitespace = white
    let reader = SelectableParagraph(frame: .zero, textContainer: nil)
  #else
    _ = NSApplication.shared
    let reader = NSTextView(usingTextLayoutManager: true)
    reader.isVerticallyResizable = false
    reader.drawsBackground = false
    reader.textContainerInset = .zero
    reader.textContainer!.lineFragmentPadding = 0
  #endif
  var failures = [String]()
  let brace = String(Unicode.Scalar(UInt32(0xFDD0))!)
  let symbol = brace + "16 0" + brace + "\u{2060}"
  for three in [false, true] {
    for (name, token, mixed) in [
      ("plain", "H", false), ("symbol", symbol, false), ("button", "Go", false),
      ("larger word", "H", true),
      ("picture", "\u{FFFC}4 12 2 H", false), ("pill button", "\u{FFFC}4 0 0 H", true),
    ] {
      let expected: [CGFloat] =
        three ? [36, mixed ? 118 : 81, mixed ? 173 : 126] : [mixed ? 73 : 36]
      let height: CGFloat = (three ? 90 : 0) + (mixed ? 92 : 45)
      let frame = CGRect(x: 0, y: 0, width: 240, height: height)
      let parts =
        name == "plain"
        ? [(three ? "H\nH H\nH" : "H H", font)]
        : [
          (three ? "H\nH " : "H ", font), (token, mixed ? large : font), (three ? "\nH" : "", font),
        ]
      let content = NSMutableAttributedString()
      for (s, face) in parts where !s.isEmpty {
        let run = NSMutableAttributedString(
          string: s,
          attributes: [
            .font: face, .paragraphStyle: NSParagraphStyle(), .foregroundColor: AtomColor.black,
          ])
        if name == "button" && s == token {
          run.addAttribute(
            NSAttributedString.Key("ExactInlineTarget"), value: 2, range: NSRange(0..<run.length))
        }
        content.append(atomRun(roomRun(run, content.length)))
      }
      let text = placeRooms(content)
      func check(_ path: String, _ h: CGFloat, _ ink: [CGFloat]) {
        print(path, name, h, ink)
        if h != height || ink != expected {
          failures.append(
            "\(path) \(name) measured \(h) at \(ink), expected \(height) at \(expected)")
        }
      }
      reader.frame = frame
      #if canImport(UIKit)
        let runs = parts.filter { !$0.0.isEmpty }.map {
          GapRun(text: $0.0, size: Float($0.1.pointSize), button: name == "button" && $0.0 == token)
        }
        let p = ExactSceneMeasureParagraph(whitespace: white)
        for worker in [false, true] {
          let m = MultilineLineHeightMain.gapMeasure(runs, p, worker: worker, width: 240)
          if m.height != Float(height) || m.baseline != Float(expected[0]) {
            failures.append("worker \(worker) \(name) measured \(m)")
          }
        }
        gapRuns = runs
        let label = TypographyLabel(frame: frame)
        (label.font, label.textColor) = (font, .black)
        host.applyTypography(label, 1, text: runs[0].text)
        check("label", label.sizeThatFits(frame.size).height, baselines(label))
        if name == "plain" {
          host.snapshot!.words = text.string
          applySelectableParagraph(host, 1, reader)
        } else {
          reader.display(reader.formatted(text, host, 1, white))
        }
      #else
        let source = strutted(text, font as CTFont)
        let frameText = atomAdvances(source)
        let frameSetter = CTFramesetterCreateWithAttributedString(frameText)
        let path = CGPath(rect: CGRect(x: 0, y: 0, width: 240, height: 500), transform: nil)
        let frameLines =
          CTFrameGetLines(CTFramesetterCreateFrame(frameSetter, CFRange(), path, nil)) as! [CTLine]
        var top: CGFloat = 0
        let origins = frameLines.map { line -> CGFloat in
          let box = normalBox(line)!
          defer { top += box.above + box.below }
          return top + box.above
        }
        check("label", top, origins)
        let lines = readerLines(source, reader)
        if reader.string.isEmpty {
          reader.textContentStorage!.textStorage = NSTextStorage(attributedString: lines)
        } else {
          reader.textStorage!.setAttributedString(lines)
        }
      #endif
      let layout = reader.textLayoutManager!
      layout.ensureLayout(for: layout.documentRange)
      check("reader", layout.usageBoundsForTextContainer.height, baselines(reader))
    }
  }
  // A paragraph style on the storage would raise every wrapped line to the largest size.
  let wrapped = NSMutableAttributedString(
    string: "HH H HH",
    attributes: [
      .font: font, .paragraphStyle: NSParagraphStyle(), .foregroundColor: AtomColor.black,
    ])
  wrapped.addAttribute(.font, value: large, range: NSRange(3..<4))
  reader.frame = CGRect(x: 0, y: 0, width: 75, height: 190)
  #if canImport(UIKit)
    reader.display(reader.formatted(wrapped, host, 1, white))
    reader.selectedRange = NSRange(3..<4)
  #else
    reader.textStorage!.setAttributedString(readerLines(strutted(wrapped, font as CTFont), reader))
    reader.setSelectedRange(NSRange(3..<4))
  #endif
  for width: CGFloat in [75, 240, 75] {
    reader.frame.size.width = width
    #if canImport(UIKit)
      reader.layoutIfNeeded()
      let selected = reader.selectedRange
    #else
      resizeReader(reader.textLayoutManager)
      let selected = reader.selectedRange()
      // AppKit draws the selection behind the letter whose ink we read.
      reader.setSelectedRange(NSRange())
    #endif
    let layout = reader.textLayoutManager!
    layout.ensureLayout(for: layout.documentRange)
    let h = layout.usageBoundsForTextContainer.height
    let ink = baselines(reader)
    #if canImport(AppKit)
      reader.setSelectedRange(selected)
    #endif
    print("wrapped", width, h, ink)
    if h != (width == 75 ? 182 : 92) || ink != (width == 75 ? [36, 118, 173] : [73])
      || selected != NSRange(3..<4)
    {
      failures.append("wrapped at \(width) got \(h) at \(ink), selected \(selected)")
    }
  }
  precondition(failures.isEmpty, failures.joined(separator: "\n"))
  print("READERS_PASSED")
}
