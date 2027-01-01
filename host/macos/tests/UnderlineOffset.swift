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
      for words in ["H H H", "H p H", "H H H H H H H H H", "שלום עולם", "inner"] {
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
          if words == "H p H", distance == 4 {
            let green = (0..<width).filter { x in
              let i = 4 * (width * (baseline + 9) + x)
              return Int(data[i + 1]) > 80 + Int(max(data[i], data[i + 2]))
            }
            precondition(green.last! - green.first! - green.count > 5, "gap around the descender")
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
}
