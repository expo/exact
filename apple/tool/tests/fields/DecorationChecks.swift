import UIKit

@MainActor final class DecorationChecks {
  private weak var host: SessionView?
  private var paragraph: NSTextLayoutFragment?
  private var failures: [String] = []
  private var stage = 0
  private var attempts = 0
  private let values = [
    "hi @sam", "hi @sam7", "hi @sam78 ok", "hi @sam7", "hi @sあm7", "hi @sあm7",
    "hi @sあm7 x", "🌊🌊 @ok", "🌊🌊 @ok",
  ]

  init(_ host: SessionView) {
    self.host = host
    host.overrideUserInterfaceStyle = .light
    DispatchQueue.main.async { self.next() }
  }

  private func next() {
    attempts += 1
    guard let host, host.acknowledgement == nil,
      let area = host.views.values.compactMap({ $0 as? UITextView }).first,
      area.text == values[stage], host.dirtyFields[UInt32(area.tag)] == nil
    else {
      if attempts == 80 {
        let current = self.host?.views.values.compactMap { $0 as? UITextView }.first?.text
        failures.append("stage \(stage) waiting for \(values[stage]), got \(current ?? "nil")")
        finish()
      } else {
        later()
      }
      return
    }
    let start = stage >= 7 ? 5 : 3
    let end = stage == 2 ? 9 : (stage == 0 ? 7 : 8)
    checkPaint(area, start, end)
    if stage > 0 && stage < 7 {
      let caret = [0, 8, 12, 8, 6, 6, 10][stage]
      if area.selectedRange != NSRange(location: caret, length: 0) {
        failures.append("stage \(stage) caret \(area.selectedRange)")
      }
    }
    switch stage {
    case 0:
      area.becomeFirstResponder()
      area.selectedRange = NSRange(location: 7, length: 0)
      area.insertText("7")
    case 1:
      area.smartInsertDeleteType = .no
      UIPasteboard.general.string = "8 ok"
      area.paste(nil)
    case 2:
      area.undoManager?.undo()
    case 3:
      area.selectedRange = NSRange(location: 5, length: 1)
      area.setMarkedText("あ", selectedRange: NSRange(location: 1, length: 0))
      DispatchQueue.main.async {
        if let mark = area.markedTextRange, area.text(in: mark) == "あ" {
          area.unmarkText()
        } else {
          self.failures.append("lost marked text")
        }
        self.later()
      }
      stage += 1
      attempts = 0
      return
    case 4:
      host.overrideUserInterfaceStyle = .dark
    case 5:
      area.selectedRange = NSRange(location: 8, length: 0)
      area.insertText(" x")
    case 6, 7:
      host.press(host.views.values.compactMap { $0 as? UIButton }.first!)
    default:
      finish()
      return
    }
    stage += 1
    attempts = 0
    later()
  }

  private func later() {
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { self.next() }
  }

  private func checkPaint(_ area: UITextView, _ start: Int, _ end: Int) {
    guard let manager = area.textLayoutManager, let content = manager.textContentManager else {
      failures.append("missing TextKit 2")
      return
    }
    let origin = content.documentRange.location
    if stage == 7 { paragraph = manager.textLayoutFragment(for: origin) }
    if stage == 8 && (paragraph == nil || paragraph !== manager.textLayoutFragment(for: origin)) {
      failures.append("paint alone replaced the paragraph layout")
    }
    let traits = area.traitCollection
    let expected = controlColour(0xd520_52ff, 0xff85_adff).resolvedColor(with: traits)
    let yellow = controlColour(0xffdd_88ff, 0xffdd_88ff).resolvedColor(with: traits)
    var ink = IndexSet()
    var background = IndexSet()
    var underline = IndexSet()
    manager.enumerateRenderingAttributes(from: origin, reverse: false) { _, attributes, range in
      let a = content.offset(from: origin, to: range.location)
      let b = content.offset(from: origin, to: range.endLocation)
      if (attributes[.foregroundColor] as? UIColor)?.resolvedColor(with: traits) == expected {
        ink.insert(integersIn: a..<b)
      }
      if (attributes[.backgroundColor] as? UIColor)?.resolvedColor(with: traits) == yellow {
        background.insert(integersIn: a..<b)
      }
      if (attributes[.underlineStyle] as? Int) == 1 { underline.insert(integersIn: a..<b) }
      return true
    }
    let expectedInk = stage == 8 ? IndexSet() : IndexSet(integersIn: start..<end)
    let tag = stage == 8 ? IndexSet() : IndexSet(integer: start)
    if ink != expectedInk || background != tag || underline != tag {
      failures.append(
        "stage \(stage) ink \(Array(ink)), background \(Array(background)), underline \(Array(underline))"
      )
    }
    if (traits.userInterfaceStyle == .dark) != (stage >= 5) { failures.append("wrong appearance") }
    let stored = area.textStorage.attribute(.foregroundColor, at: start, effectiveRange: nil)
    if [stored, area.typingAttributes[.foregroundColor]].contains(where: {
      ($0 as? UIColor)?.resolvedColor(with: traits) == expected
    }) {
      failures.append("stage \(stage) decoration leaked into the editor")
    }
  }

  private func finish() {
    let row: [String: Any] = ["failures": failures, "steps": stage + 1]
    let path = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("decorations.json")
    try! JSONSerialization.data(withJSONObject: row).write(to: path, options: .atomic)
  }
}
