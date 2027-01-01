// At 30px the tops measured from the baseline for 0, 4px, 10% and -3px
// are 0, 4, 3 and -3 pixels. Use the baseline of each laid-out line.
@MainActor private func checkOffsets(_ host: SessionView, _ scene: Snapshot, _ label: SceneTextView)
{
  let font = NSFont(name: "Arial", size: 30)!
  label.appearance = NSAppearance(named: .aqua)
  let reader = MacParagraph(frame: label.frame)
  reader.isEditable = false
  reader.isSelectable = true
  reader.drawsBackground = false
  host.addSubview(reader)
  defer { reader.removeFromSuperview() }
  var initial: Int?
  for distance: Float in [0, 4, 3, -3] {
    withUnsafePointer(to: ExactTextLineInk(lines: 7, underline_offset: distance)) { row in
      scene.raw = row
      defer { scene.raw = nil }
      for words in ["H H H", "H p H", "H H H H H H H H H", "שלום עולם", "H שלום H", "inner"] {
        scene.runs = words == "inner" ? [("H H ", font), ("H", font)] : []
        var fonts = MacUpdateFonts()
        let runs = MacInlineRuns(host, scene, 0, "", &fonts)
        label.configure(
          text: words, font: font, lightInk: 255, darkInk: 255, hasInk: true,
          alignment: .natural, decoration: 3, spacing: 0, lineHeight: 48, clamp: 0,
          ellipsis: false, whitespace: 0, runs: runs, lineInk: TextLineInk(scene, 1))
        label.updateLayer()
        let model = label.label!
        let text = label.readerText(model)
        let width = 2 * Int(label.bounds.width)
        let (_, origins) = label.textLines(model, text)
        if words == "H H H" {
          reader.textStorage!.setAttributedString(text)
          if let layout = reader.textLayoutManager {
            layout.ensureLayout(for: layout.documentRange)
          }
          let image = pixels(
            reader, scale: 2, space: CGColorSpace(name: CGColorSpace.sRGB)!, direct: true)
          let green = stride(from: 0, to: image.count, by: 4).first { i in
            Int(image[i + 1]) > 80 + Int(max(image[i], image[i + 2]))
          }
          let top = green! / (4 * width)
          if initial == nil { initial = top }
          precondition(
            top == initial! + Int(distance * 2), "selectable offset \(distance) at \(top)")
        }
        precondition(origins.count == (words.count > 12 ? 2 : 1))
        let data = pixels(label, scale: 2, space: CGColorSpace(name: CGColorSpace.sRGB)!)
        for point in origins {
          let baseline = Int((2 * point.y).rounded())
          if distance == 4 && (words == "H p H" || words.contains("שלום")) {
            let green = (0..<width).filter { x in
              let i = 4 * (width * (baseline + 9) + x)
              return Int(data[i + 1]) > 80 + Int(max(data[i], data[i + 2]))
            }
            if words == "H p H" {
              precondition(green.last! - green.first! - green.count > 5, "gap around the descender")
            } else {
              let width = (words as NSString).size(withAttributes: [.font: font]).width
              precondition(
                abs(CGFloat(green.first!) - 2 * point.x) <= 2
                  && abs(CGFloat(green.count) - 2 * width) <= 2, "RTL span")
            }
          }
          let rows = ((baseline - 16)...(baseline + 18)).filter { y in
            (0..<width).contains { x in
              let i = 4 * (width * y + x)
              return Int(data[i + 1]) > 80 + Int(max(data[i], data[i + 2]))
            }
          }
          precondition(
            rows.first.map { abs($0 - baseline - Int(distance * 2)) <= 1 } == true,
            "\(words) offset \(distance) baseline \(baseline) rows \(rows)")
        }
      }
    }
  }
  withUnsafePointer(to: ExactTextLineInk(lines: 5, underline_offset: 4)) { row in
    scene.raw = row
    defer { scene.raw = nil }
    let width = 2 * Int(label.bounds.width)
    for middle in [false, true] {
      label.configure(
        text: "H pppppppppppp HH", font: font, lightInk: 255, darkInk: 255, hasInk: true,
        alignment: .natural, decoration: 3, spacing: 0, lineHeight: 48, clamp: 1,
        ellipsis: true, keepsEnd: middle, whitespace: 0, lineInk: TextLineInk(scene, 1))
      label.updateLayer()
      let data = pixels(label, scale: 2, space: CGColorSpace(name: CGColorSpace.sRGB)!)
      var letters = IndexSet()
      var green = IndexSet()
      for i in 0..<(data.count / 4) where data[4 * i + 3] > 100 {
        if data[4 * i + 1] > 100 { green.insert(i % width) } else { letters.insert(i % width) }
      }
      precondition(abs(green.last! - letters.last!) <= 5, "underline ends with the visible line")
      // Each visible p cuts one gap. The middle ellipsis preserves the last two capitals.
      precondition(green.rangeView.count == (middle ? 3 : 6), "gaps in the shortened line")
    }
  }
  var attrs: [NSAttributedString.Key: Any] = [
    .font: font, .foregroundColor: NSColor.black, .underlineColor: NSColor.green,
    .underlineStyle: 1,
  ]
  var metrics = DecorationMetrics()
  readOffset(&metrics, ExactTextLineInk(lines: 5, underline_offset: -12))
  markOffset(metrics, &attrs)
  reader.textStorage!.setAttributedString(
    NSAttributedString(string: "H \u{1F534} H", attributes: attrs))
  if let layout = reader.textLayoutManager { layout.ensureLayout(for: layout.documentRange) }
  let data = pixels(reader, scale: 2, space: CGColorSpace(name: CGColorSpace.sRGB)!, direct: true)
  var green = IndexSet()
  var red = IndexSet()
  let width = 2 * Int(label.bounds.width)
  for i in 0..<(data.count / 4) where data[4 * i + 3] > 100 {
    if data[4 * i + 1] > 150 && data[4 * i + 2] < 90 { green.insert(i % width) }
    if data[4 * i + 2] > 150 && data[4 * i + 1] < 90 { red.insert(i % width) }
  }
  precondition(
    !green.isEmpty && !red.isEmpty && green.intersection(red).count < 10,
    "reader ink stays in front of the line")
}
