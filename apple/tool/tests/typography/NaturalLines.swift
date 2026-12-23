
// Lines without an authored height.
extension MultilineLineHeightMain {
  static func naturalHeights() {
    let heading = "Landmarks"
    for size: Float in [17, 33] {
      let font = UIFont.systemFont(ofSize: CGFloat(size))
      for text in [heading, "A🧩Z", "Guest Anderson photographs extraordinary mountains near Yosemite"] {
        let label = UILabel()
        label.numberOfLines = 0
        label.attributedText = NSAttributedString(string: text, attributes: [.font: font])
        for width: Float in [137, 2200] {
          let fit = label.sizeThatFits(CGSize(width: CGFloat(width), height: .greatestFiniteMagnitude))
          let measured = measure(text, fontSize: size, lineHeight: nil, width: width)
          check(measured.height == Float(fit.height),
            "natural height \(text) size \(size) width \(width) measured \(measured.height) native \(fit.height)")
        }
      }
    }

    // Reuse the same request across display changes, including a return to the first screen.
    let font = UIFont.systemFont(ofSize: 17)
    let raw = (heading as NSString).size(withAttributes: [.font: font]).height
    for scale: CGFloat in [3, 2, 1, 3] {
      UITraitCollection(displayScale: scale).performAsCurrent {
        let measured = measure(heading, fontSize: 17, lineHeight: nil, width: 2200)
        check(measured.height == Float(ceil(raw * scale) / scale), "natural height at scale \(scale)")
      }
    }
  }

  // Arial has a line gap. The system fonts have none.
  static func lineGap() {
    let scale = UIScreen.main.scale
    let regular = UIFont(name: "ArialMT", size: 64)!
    let bold = UIFont(name: "Arial-BoldMT", size: 64)!
    let small = UIFont.systemFont(ofSize: 40)
    let gap = regular.leading.rounded()
    let line = regular.ascender.rounded() - regular.descender.rounded() + gap
    let first = regular.ascender.rounded() + floor(gap / 2)
    check(gap > 1, "the fixture needs a line gap")

    func measured(_ texts: [String], _ fonts: [UIFont], _ p: ExactSceneMeasureParagraph)
      -> ExactSceneMetrics
    {
      var offset: UInt32 = 0
      let runs = texts.enumerated().map { index, text in
        defer { offset += UInt32(text.utf8.count) }
        return ExactSceneMeasureRun(
          style: ExactSceneResolvedStyle(family: UInt32(index)), text_offset: offset,
          text_count: UInt32(text.utf8.count))
      }
      return runs.withUnsafeBufferPointer { runs in
        Array(texts.joined().utf8).withUnsafeBufferPointer { bytes in
          TextMeasurementResources().measure(runs, p, bytes, 80) { fonts[Int($0.family)] }
        }
      }
    }

    let view = SessionView()
    let label = TypographyLabel()
    (label.font, label.textColor) = (regular, .black)
    for (text, clamp, lines) in [("H", 0, 1), ("H H H", 0, 3), ("H H H", 2, 2)] {
      var p = ExactSceneMeasureParagraph()
      p.clamp = UInt32(clamp)
      let m = measured([text], [regular], p)
      check(m.height == Float(line) * Float(lines) && m.baseline == Float(first),
        "line gap over \(lines) lines measured \(m.height) at \(m.baseline)")
      view.snapshot!.style.clamp = p.clamp
      view.applyTypography(label, 1, text: text)
      label.bounds = CGRect(x: 0, y: 0, width: 80, height: CGFloat(m.height))
      let ink = inkEdge(label, scale)
      let expected = inkEdge(label, scale, baseline: first + CGFloat(lines - 1) * line)
      check(expected > 0 && ink == expected, "line gap drew line \(lines) at \(ink), not \(expected)")

      p.trim = SceneKernelTextBoxTrim.trimend.rawValue
      p.edge = SceneKernelTextBoxEdge.textalphabetic.rawValue
      check(trimMetrics(p, m, regular).height == Float(first + CGFloat(lines - 1) * line),
        "line gap below the trimmed edge")
    }

    let paragraph = ExactSceneMeasureParagraph()
    let shared = measured(["H ", "H"], [regular, bold], paragraph)
    check(shared.height == Float(2 * line) && shared.baseline == Float(first),
      "line gap of two faces measured \(shared.height) at \(shared.baseline)")

    // Without a common line, keep the height UILabel gives the runs.
    let mixed = NSMutableAttributedString()
    for font in [regular, small] {
      mixed.append(NSAttributedString(string: "H", attributes: lineAttributes(font, nil, .natural)))
    }
    let native = UILabel()
    native.numberOfLines = 0
    native.attributedText = mixed
    let fit = native.sizeThatFits(CGSize(width: 80, height: CGFloat.greatestFiniteMagnitude))
    let own = measured(["H", "H"], [regular, small], paragraph)
    check(own.height == Float(ceil(fit.height * scale) / scale),
      "mixed line gap measured \(own.height), UILabel \(fit.height)")
  }
}
