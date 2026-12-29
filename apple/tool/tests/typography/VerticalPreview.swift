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
    print("VERTICAL_PASSED")
    exit(0)
  }
}
