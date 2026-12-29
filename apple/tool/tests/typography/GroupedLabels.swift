import UIKit

@main @MainActor
final class GroupedLabels: NSObject, UITableViewDataSource {
  let heading = "Language and keyboard preferences for new recordings"
  let footer = "To change the keyboard language, tap … on the keyboard."

  func tableView(_ table: UITableView, titleForHeaderInSection section: Int) -> String? { heading }
  func tableView(_ table: UITableView, titleForFooterInSection section: Int) -> String? { footer }
  func tableView(_ table: UITableView, numberOfRowsInSection section: Int) -> Int { 1 }
  func tableView(_ table: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
    UITableViewCell()
  }

  // The last line can lose a word without changing the height of the label.
  static func lastLine(_ label: UILabel) -> Int {
    let format = UIGraphicsImageRendererFormat()
    (format.scale, format.preferredRange) = (1, .standard)
    let image = UIGraphicsImageRenderer(size: label.bounds.size, format: format).image { _ in
      label.drawText(in: label.bounds)
    }.cgImage!
    let bytes = [UInt8](image.dataProvider!.data! as Data)
    let bottom = image.height - Int(label.font.lineHeight * 0.8)
    return (0..<image.width).last { x in
      (bottom..<image.height).contains { y in bytes[y * image.bytesPerRow + x * 4 + 3] > 50 }
    } ?? -1
  }

  static func main() async {
    let large = CommandLine.arguments[1] != "large"
    let source = GroupedLabels()
    let view = SessionView()
    let label = TypographyLabel()
    let worker = WorkerCoreTextMeasurer()
    var failed = false
    func check(_ ok: Bool, _ message: String) {
      if !ok {
        print("FAIL \(message)")
        failed = true
      }
    }
    func compare(
      _ words: String, _ width: CGFloat, _ family: UInt32, _ size: Float,
      _ expected: CGFloat?, _ native: UILabel? = nil, height: Float? = nil,
      clamp: UInt32 = 0, overflow: UInt32 = 0, white: SceneKernelWhiteSpace = .normal,
      hyphens: SceneKernelHyphens = .manual, decoration: UInt32 = 0
    ) async {
      let weight: UInt32 = family == 65533 ? 400 : 600
      var style = ExactSceneResolvedStyle(size: size, weight: weight, family: family)
      if let height { (style.line_height_set, style.line_height) = (1, height) }
      let bytes = Array(words.utf8)
      let runs = [ExactSceneMeasureRun(style: style, text_count: UInt32(bytes.count))]
      let paragraph = ExactSceneMeasureParagraph(
        strut: style, clamp: clamp, overflow: overflow, whitespace: white.rawValue,
        hyphens: hyphens.rawValue)
      let main = runs.withUnsafeBufferPointer { runs in
        bytes.withUnsafeBufferPointer {
          StyledTextMeasurer.shared.measure(runs, paragraph, $0, Float(width))
        }
      }
      let background = await Task.detached {
        runs.withUnsafeBufferPointer { runs in
          bytes.withUnsafeBufferPointer { worker.measure(runs, paragraph, $0, Float(width)) }
        }
      }.value
      view.font = .systemFont(ofSize: CGFloat(size))
      view.snapshot!.style = ExactSceneTextStyle(
        family: family, hyphens: hyphens.rawValue, weight: weight,
        line_height_set: style.line_height_set, line_height: style.line_height,
        whitespace: white.rawValue, clamp: clamp, overflow: overflow, decoration: decoration)
      view.snapshot!.words = words
      view.applyLabel(label, 1)
      let offered = width == 0 || white == .pre ? CGFloat(main.width) : width
      let shown = label.sizeThatFits(CGSize(width: offered, height: 2000))
      let expected = expected ?? shown.height
      if width == 0 || white == .pre || white == .nowrap {
        check(
          main.width == background.width && main.width > 0 && main.width.isFinite, "intrinsic width"
        )
      }
      label.bounds = CGRect(x: 0, y: 0, width: offered, height: shown.height)
      print(width, words, main.height, background.height, shown.height, "expected", expected)
      for result in [CGFloat(main.height), CGFloat(background.height), shown.height] {
        check(abs(result - expected) < 0.02, "height \(result), expected \(expected)")
      }
      if overflow != 0 {
        check(
          abs(CGFloat(main.width) - shown.width) < 1 && main.width == background.width,
          "truncated width \(main.width), \(background.width), expected \(shown.width)")
      }
      if let native {
        let (ours, system) = (lastLine(label), lastLine(native))
        print("last", ours, system, "UIKit", native.bounds)
        check(abs(native.bounds.height - expected) < 0.02, "UIKit height")
        check(system > 0 && abs(ours - system) <= 2, "last line")
        check(abs(CGFloat(main.width) - native.bounds.width) < 1, "main width \(main.width)")
        check(
          abs(CGFloat(background.width) - native.bounds.width) < 1,
          "worker width \(background.width)")
      }
    }
    func find(_ view: UIView) -> UILabel? {
      view as? UILabel ?? view.subviews.lazy.compactMap(find).first
    }
    let size: Float = large ? 53 : 17
    let first: CGFloat = large ? 63 + 1 / 3 : 20 + 1 / 3
    let pitch: CGFloat = large ? 62 : 22
    let cases: [(CGFloat, Int, Int)] =
      large ? [(375, 6, 5), (402, 5, 4), (440, 4, 4)] : [(375, 2, 2), (402, 2, 2), (440, 2, 1)]
    for (width, heads, feet) in cases {
      let table = UITableView(
        frame: CGRect(x: 0, y: 0, width: width, height: 2000), style: .insetGrouped)
      // The row inset varies by OS. Give both labels the same 303, 330 and 368 point offers.
      let margin = 36 - table.separatorInset.left
      table.layoutMargins = UIEdgeInsets(top: 0, left: margin, bottom: 0, right: margin)
      table.dataSource = source
      table.layoutIfNeeded()
      let header = table.headerView(forSection: 0)!
      let footer = table.footerView(forSection: 0)!
      header.layoutIfNeeded()
      footer.layoutIfNeeded()
      let offer = width - 72
      print("table", width, "margin", margin, "offer", offer)
      await compare(
        source.heading, offer, 65534, size, first + CGFloat(heads - 1) * pitch, find(header)!)
      let footHeight: CGFloat = large ? 52 + 2 / 3 : 15 + 2 / 3
      await compare(
        source.footer, offer, 65533, large ? 44 : 13,
        footHeight + CGFloat(feet - 1) * (large ? 50 : 16), find(footer)!)
    }
    await compare("About", 330, 65534, size, first)
    let count = worker.cachedLabels
    await compare("About", 303, 65534, size, first)
    check(worker.cachedLabels == count, "one entry for a fitting title at two widths")
    await compare(source.heading, -0.0, 65534, size, nil)
    await compare(source.heading, 303, 65534, size, first, clamp: 1)
    await compare(source.heading, 170, 65534, size, first + pitch, clamp: 2)
    await compare(
      source.heading, 170, 65534, size, first + pitch, clamp: 2,
      overflow: SceneKernelTextOverflow.ellipsis.rawValue)
    await compare(source.heading, 303, 65534, size, first, white: .nowrap)
    await compare(source.heading, -0.0, 65534, size, first, white: .nowrap)
    await compare(source.heading + "\nMore", 303, 65534, size, first + pitch, white: .pre)
    let longWords = "electroencephalographically electroencephalographically"
    await compare(longWords, 140, 65534, size, nil, hyphens: .auto)
    await compare(longWords, 140, 65534, size, nil)

    await compare(source.heading, 330, 65534, size, large ? 350 : 72, height: large ? 70 : 36)
    if large {
      await compare(source.heading, 330, 65534, 17, 42 + 1 / 3)
      await compare(source.footer, 330, 65533, 13, 31 + 2 / 3)
    } else {
      await compare("  " + source.footer + "  ", 303, 65533, 13, 31 + 2 / 3, decoration: 1)
      check(abs(lastLine(label) - 81) <= 2, "attributed footer keeps the last two words")
      view.font = .systemFont(ofSize: 17)
      view.snapshot!.style = ExactSceneTextStyle(weight: 600, decoration: 1)
      view.applyLabel(label, 1)
      check(
        label.font == .systemFont(ofSize: 17, weight: .semibold) && label.lineBreakStrategy == [],
        "reused semibold label")
    }
    if !failed { print("PASS") }
  }
}
