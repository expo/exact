extension MultilineLineHeightMain {
  static func verticalPreview() {
    let view = SessionView()
    let label = TypographyLabel()
    let sample = "「今日は、ABCを読む。」"
    let format = UIGraphicsImageRendererFormat()
    (format.scale, format.preferredRange) = (1, .standard)
    for (size, columns) in [(17, 2), (34, 4)] {
      let runs = [GapRun(text: sample, family: 0, size: Float(size))]
      let paragraph = ExactSceneMeasureParagraph(direction: 4)
      for worker in [false, true] {
        let m = gapMeasure(runs, paragraph, height: 40, worker: worker, width: 130)
        check(
          m.height == Float(columns * 40) && m.width <= 130 && m.baseline == 20,
          "vertical size \(size) worker \(worker) got \(m)")
      }
      view.font = .systemFont(ofSize: CGFloat(size))
      view.snapshot!.words = sample
      view.snapshot!.style = ExactSceneTextStyle(line_height_set: 1, line_height: 40, decoration: 4)
      view.applyLabel(label, 1)
      label.bounds = CGRect(x: 0, y: 0, width: 200, height: 130)
      let image = UIGraphicsImageRenderer(size: label.bounds.size, format: format).image {
        label.layer.render(in: $0.cgContext)
      }.cgImage!
      let bytes = [UInt8](image.dataProvider!.data! as Data)
      for column in 0..<5 {
        let ink = (0..<130).filter { y in
          (0..<40).contains { x in
            bytes[y * image.bytesPerRow + (199 - column * 40 - x) * 4 + 3] > 50
          }
        }
        check((ink.count > 10) == (column < columns), "vertical column \(column) at \(size)")
        if column == 0 { check(ink.last ?? 0 > 75, "first column reads down") }
      }
      check(label.text == sample, "vertical reading order")
    }
    // Compare the same ink regions as the Core Text fixture on macOS at 2x.
    format.scale = 2
    view.font = .systemFont(ofSize: 20)
    view.snapshot!.words = sample + "🍵2026年（株）ー…—"
    view.snapshot!.style.line_height = 24
    view.applyLabel(label, 1)
    label.bounds = CGRect(x: 0, y: 0, width: 96, height: 130)
    let image = UIGraphicsImageRenderer(size: label.bounds.size, format: format).image {
      label.layer.render(in: $0.cgContext)
    }.cgImage!
    let pixels = [UInt8](image.dataProvider!.data! as Data)
    func ink(_ xs: Range<Int>, _ ys: Range<Int>) -> CGRect {
      var box = CGRect.null
      for y in ys {
        for x in xs where pixels[y * image.bytesPerRow + x * 4 + 3] > 127 {
          box = box.union(CGRect(x: x, y: y, width: 1, height: 1))
        }
      }
      return box
    }
    let bracket = ink(144..<192, 0..<37)
    let comma = ink(144..<192, 152..<184)
    let latin = ink(96..<144, 0..<79)
    check(bracket.midX > 168 && !bracket.isNull, "opening bracket \(bracket)")
    check(comma.midX > 168 && comma.midY < 166 && !comma.isNull, "comma \(comma)")
    check(latin.height > latin.width && abs(latin.midX - 120) <= 1, "sideways ABC \(latin)")
    columnStyles()
    columnMeasurements()
    columnDirection()
    print("VERTICAL_PASSED")
    exit(0)
  }

  static func previewInk(_ label: UILabel) -> (box: CGRect, white: Int, green: Int) {
    let format = UIGraphicsImageRendererFormat()
    (format.scale, format.preferredRange) = (1, .standard)
    let image = UIGraphicsImageRenderer(size: label.bounds.size, format: format).image { _ in
      label.drawText(in: label.bounds)
    }.cgImage!
    let pixels = [UInt8](image.dataProvider!.data! as Data)
    var box = CGRect.null
    var (white, green) = (0, 0)
    for y in 0..<image.height {
      for x in 0..<image.width {
        let i = y * image.bytesPerRow + x * 4
        if pixels[i + 3] <= 127 { continue }
        box = box.union(CGRect(x: x, y: y, width: 1, height: 1))
        if pixels[i + 1] > 127 {
          if pixels[i] > 127 && pixels[i + 2] > 127 { white += 1 }
          if pixels[i] == 0 && pixels[i + 2] == 0 { green += 1 }
        }
      }
    }
    return (box, white, green)
  }

  static func columnStyles() {
    let view = SessionView()
    let label = TypographyLabel(frame: CGRect(x: 0, y: 0, width: 140, height: 130))
    view.font = .systemFont(ofSize: 20)
    view.snapshot!.style = ExactSceneTextStyle(line_height_set: 1, line_height: 24, decoration: 4)
    view.snapshot!.words = "日本"
    if #available(iOS 17, *) {
      label.traitOverrides.userInterfaceStyle = .dark
      label.updateTraitsIfNeeded()
      check(label.traitCollection.userInterfaceStyle == .dark, "dark traits")
      label.textColor = .label
      view.applyLabel(label, 1)
      check(previewInk(label).white > 10, "vertical dark ink")
    }
    label.textColor = .green
    view.snapshot!.words = "今日"
    view.applyLabel(label, 1)
    check(previewInk(label).green > 10, "vertical authored ink")
    for (alignment, y): (UInt32, CGFloat) in [(1, 20), (2, 65), (3, 110)] {
      view.snapshot!.style.alignment = alignment
      view.applyLabel(label, 1)
      let box = previewInk(label).box
      check(abs(box.midY - y) < 3, "vertical alignment \(alignment) at \(box)")
    }
    let split = NSMutableAttributedString(attributedString: label.attributedText!)
    split.addAttribute(
      .foregroundColor, value: UIColor.white, range: NSRange(location: 1, length: 1))
    label.attributedText = split
    let colors = previewInk(label)
    check(colors.white > 10 && colors.green > 10, "vertical run and label colors")
    view.snapshot!.style.alignment = 1
    view.snapshot!.style.decoration = 0
    view.applyLabel(label, 1)
    let horizontal = previewInk(label).box
    check(horizontal.width > horizontal.height, "horizontal-tb after vertical \(horizontal)")
    view.snapshot!.style.decoration = 4
    view.applyLabel(label, 1)
    let vertical = previewInk(label).box
    check(vertical.height > vertical.width, "restored columns \(vertical)")
    view.resetRecycledTypography(label)
    label.text = "Font size"
    let reused = previewInk(label).box
    check(reused.width > reused.height, "recycled horizontal label \(reused)")
  }

  static func columnDirection() {
    let font = UIFont.systemFont(ofSize: 17)
    let rtl = ExactSceneMeasureParagraph(direction: 5)
    for word in ["אבV.", "V.אב"] {
      let runs = [GapRun(text: word, family: 0, size: 17)]
      let style = lineAttributes(font, nil, .natural, .byWordWrapping, 0, .rightToLeft)
      let text = NSAttributedString(string: word, attributes: style)
      let width = Float(VerticalText(text, font as CTFont, nil, 0, 130).advance)
      for worker in [false, true] {
        let m = gapMeasure(runs, rtl, worker: worker, width: 130)
        check(
          abs(m.width - width) < 0.01,
          "vertical RTL \(word) measured \(m.width), expected \(width), worker \(worker)")
      }
    }
    let runs = [GapRun(text: "ABC", family: 0, size: 17)]
    _ = gapMeasure(runs, rtl, width: 0)
    let bytes = StyledTextMeasurer.shared.byteCount
    _ = gapMeasure(runs, rtl, width: 130)
    check(StyledTextMeasurer.shared.byteCount > bytes, "vertical RTL reused natural width")
  }

  static func columnMeasurements() {
    let view = SessionView()
    let label = TypographyLabel(frame: CGRect(x: 0, y: 0, width: 100, height: 130))
    view.font = .systemFont(ofSize: 20)
    let runs = [
      GapRun(text: "  日   ", family: 0, size: 20), GapRun(text: " \t 本 \n", family: 0, size: 24),
      GapRun(text: "  語  ", family: 0, size: 20),
    ]
    gapRuns = runs
    defer { gapRuns = [] }
    for white: SceneKernelWhiteSpace in [.normal, .nowrap, .preline] {
      let p = ExactSceneMeasureParagraph(direction: 4, whitespace: white.rawValue)
      let main = gapMeasure(runs, p, height: 32, width: 130)
      let worker = gapMeasure(runs, p, height: 32, worker: true, width: 130)
      view.snapshot!.style = ExactSceneTextStyle(
        line_height_set: 1, line_height: 32, whitespace: white.rawValue, decoration: 4)
      view.applyLabel(label, 1)
      check(label.text == (white == .preline ? "日 本\n語" : "日 本 語"), "vertical runs \(white)")
      let box = previewInk(label).box
      check(
        (white == .preline ? box.width > 40 : box.height > 60 && box.width < 32),
        "vertical drawn runs \(white) \(box)")
      check(
        main.height == (white == .preline ? 64 : 32) && worker.height == main.height
          && worker.width == main.width && worker.baseline == main.baseline,
        "vertical spaces \(white) main \(main) worker \(worker)")
    }
    let font = gapFont(8, 16)
    let line = font.ascender.rounded() - font.descender.rounded() + font.leading.rounded()
    for worker in [false, true] {
      let m = gapMeasure(
        [GapRun(text: "H", size: 16)], ExactSceneMeasureParagraph(direction: 4), worker: worker)
      check(
        m.height == Float(line) && m.baseline == Float(line / 2),
        "vertical Arial expected \(line) got \(m) worker \(worker)")
    }
  }
}
