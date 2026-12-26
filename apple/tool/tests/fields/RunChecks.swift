import UIKit

/// Measures, presses, speaks and copies paragraphs whose elements have padding.
@MainActor final class RunChecks {
  private weak var host: SessionView?
  private var failures: [String] = []

  init(_ host: SessionView) {
    self.host = host
    host.overrideUserInterfaceStyle = .light
    wait({ self.label("presses").text == "0" }) { self.read() }
  }

  private func view(_ name: String) -> UIView {
    host?.views.values.first { $0.accessibilityIdentifier == name } ?? UIView()
  }

  private func label(_ name: String) -> UILabel { view(name) as? UILabel ?? UILabel() }

  private func check(_ holds: Bool, _ claim: String) {
    if !holds { failures.append(claim) }
  }

  private func near(_ a: CGFloat, _ b: CGFloat) -> Bool { abs(a - b) <= 1 }

  private func pixels(_ view: UIView) -> (bytes: [UInt8], width: Int, height: Int) {
    let format = UIGraphicsImageRendererFormat()
    format.scale = 4
    let image = UIGraphicsImageRenderer(bounds: view.bounds, format: format).image { _ in
      view.drawHierarchy(in: view.bounds, afterScreenUpdates: true)
    }.cgImage!
    let (width, height) = (image.width, image.height)
    var bytes = [UInt8](repeating: 0, count: width * height * 4)
    bytes.withUnsafeMutableBytes {
      CGContext(
        data: $0.baseAddress, width: width, height: height, bitsPerComponent: 8,
        bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        .draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
    }
    return (bytes, width, height)
  }

  /// The boxes in which a paragraph paints red, line by line.
  private func red(_ name: String) -> [CGRect] {
    let (bytes, width, height) = pixels(view(name))
    return (0..<max(1, height / 88)).compactMap { line in
      var box = CGRect.null
      for y in line * 88..<min(height, line * 88 + 88) {
        for x in 0..<width where bytes[(y * width + x) * 4] > 200 {
          guard bytes[(y * width + x) * 4 + 1] < 90 else { continue }
          box = box.union(CGRect(x: x, y: y, width: 1, height: 1))
        }
      }
      return box.isNull
        ? nil : CGRect(x: box.minX / 4, y: box.minY / 4, width: box.width / 4, height: 0)
    }
  }

  private func read() {
    let mono = UIFont.monospacedSystemFont(ofSize: 13, weight: .regular)
    let body = UIFont.systemFont(ofSize: 14)
    func width(_ text: String, _ font: UIFont) -> CGFloat {
      (text as NSString).size(withAttributes: [.font: font]).width
    }
    let (bare, room) = (label("bare").bounds, label("room").bounds)
    check(near(room.width, bare.width + 16), "\(room) is not 16 points wider than \(bare)")
    check(room.height == 22 && label("wrapped").bounds.height == 44, "lines of another height")
    for name in ["room", "wrapped", "cut", "outer"] {
      let text = label(name)
      let fit = text.sizeThatFits(CGSize(width: text.bounds.width, height: 1000))
      check(near(fit.height, text.bounds.height), "\(name) draws \(fit) in \(text.bounds)")
    }
    let (start, command) = (width("Run ", body), width("npm run check", mono))
    let outer = width("\u{1F469}\u{200D}\u{1F4BB} ", body)
    let painted: [(String, [(CGFloat, CGFloat)])] = [
      ("room", [(start, command + 16)]),
      // The command wraps, and its room stays at its two ends.
      ("wrapped", [(start, width("npm run", mono) + 6), (0, width("check", mono) + 10)]),
      ("outer", [(outer, command + 14)]),
    ]
    for (name, boxes) in painted {
      let found = red(name)
      check(
        found.count == boxes.count
          && zip(found, boxes).allSatisfy { near($0.minX, $1.0) && near($0.width, $1.1) },
        "\(name) paints \(found), not \(boxes)")
    }
    // A finger in the room of an element is on no character, and the text after it keeps its place.
    let after = start + command + 16 + width(" ", body)
    for (x, wanted) in [(start + 3, ",-1,-1"), (start + 8, ",4,5"), (after + 2, ",18,19")] {
      let range = characterRange(label("room"), CGPoint(x: x, y: 11))
      check(range == wanted, "the character at \(x) is \(range), not \(wanted)")
    }
    let cut = red("cut")
    check(
      cut.count == 1 && near(cut[0].minX, start) && cut[0].maxX > start + 60
        && cut[0].maxX <= 150 - width("\u{2026}", mono) + 1, "a cut line paints \(cut)")
    check(label("cut").bounds.height == 22, "a cut line wraps")
    for name in ["room", "wrapped", "cut", "grouped"] {
      let speech = label(name).accessibilityLabel
      check(speech == "Run npm run check now", "\(name) says \(speech ?? "nothing")")
    }
    let copied = copy(view("group"))
    check(copied == "Run npm run check now", "a group copies \(copied ?? "nothing")")
    press("room") { self.press("wrapped") { self.press("cut") { self.select() } } }
  }

  /// A paragraph with elements is selected as one text, and its command still takes its press.
  private func select() {
    let text = label("selected")
    let words = "Run npm run check or npm run check"
    check(text.accessibilityLabel == words, "it says \(text.accessibilityLabel ?? "nothing")")
    let copied = copy(text)
    check(copied == words, "a paragraph copies \(copied ?? "nothing")")
    let hit = host?.window?.hitTest(text.convert(CGPoint(x: 4, y: 8), to: nil), with: nil)
    check(hit is UITextInput, "a finger on its words reaches \(String(describing: hit))")
    // A selectable text has the lines of a label with the same height.
    let lines = ["lines", "lines-selected"].map { rows(view($0)) }
    check(
      lines[0].count > 2 && lines[0].count == lines[1].count
        && zip(lines[0], lines[1]).allSatisfy(near), "the lines are at \(lines)")
    press("selected") { self.finish() }
  }

  /// Where each line of ink begins, in points from the top.
  private func rows(_ view: UIView) -> [CGFloat] {
    let (bytes, width, height) = pixels(view)
    let inked = (0..<height).map { y in
      (0..<width).contains { bytes[(y * width + $0) * 4 + 3] > 128 }
    }
    return inked.indices.filter { inked[$0] && ($0 == 0 || !inked[$0 - 1]) }.map { CGFloat($0) / 4 }
  }

  private func copy(_ owner: UIView) -> String? {
    guard let reader = owner.subviews.first(where: { $0 is UITextInput }) else { return nil }
    UIPasteboard.general.string = nil
    _ = (reader as? UITextInteractionDelegate)?.interactionShouldBegin?(
      UITextInteraction(for: .nonEditable), at: CGPoint(x: 4, y: 8))
    reader.selectAll(nil)
    reader.copy(nil)
    return UIPasteboard.general.string
  }

  /// Presses the command of a paragraph in its room, where a finger finds it.
  private func press(_ name: String, _ next: @escaping () -> Void) {
    let text = label(name)
    text.layoutIfNeeded()
    guard let control = text.subviews.lazy.compactMap({ $0 as? InlineControl }).first,
      let window = host?.window, let box = control.fragments.first
    else {
      check(false, "\(name) has nothing to press")
      return next()
    }
    let before = Int(label("presses").text ?? "") ?? 0
    for (x, hits) in [(box.minX + 2, true), (box.midX, true), (box.minX - 4, false)] {
      let hit = window.hitTest(
        control.convert(CGPoint(x: x, y: box.midY), to: window), with: nil)
      check((hit === control) == hits, "\(name) at \(x) of \(box) hits \(String(describing: hit))")
    }
    control.sendActions(for: .touchUpInside)
    wait({ self.label("presses").text == String(before + 1) }) {
      self.check(self.label("presses").text == String(before + 1), "\(name) takes no press")
      next()
    }
  }

  private func wait(
    _ ready: @escaping () -> Bool, _ attempts: Int = 80, _ next: @escaping () -> Void
  ) {
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
      if attempts == 0 || self.host?.acknowledgement == nil && ready() { return next() }
      self.wait(ready, attempts - 1, next)
    }
  }

  private func finish() {
    let path = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("runs.json")
    try! JSONSerialization.data(withJSONObject: ["failures": failures]).write(
      to: path, options: .atomic)
  }
}
