import UIKit

let markdownSchemes = ["https"]

// The Rust bridge has a separate UTF-16 wire test. This double makes the
// delegate boundary observable without linking an engine into the probe.
func exact_mac_markdown(
  _ source: UnsafePointer<CChar>, _: Int, _ ranges: UnsafePointer<UInt32>, _ count: Int,
  _ command: String, _: String
) -> UnsafeMutablePointer<CChar>? {
  let offsets = Array(UnsafeBufferPointer(start: ranges, count: 2 * count))
  if command.isEmpty, String(cString: source) == "bad span" {
    return strdup(#"{"p":[],"content":[],"s":[[4,2,1,""]],"h":[],"r":[]}"#)
  }
  if command.isEmpty, String(cString: source) == "bad mark" {
    return strdup(#"{"p":[],"content":[],"s":[],"h":[[0,9]],"r":[]}"#)
  }
  if command.isEmpty, String(cString: source) == "A\n- [ ] task" {
    return strdup(#"{"p":[[2,12,4,0,0,0]],"content":[8],"s":[],"h":[],"r":[]}"#)
  }
  if command.isEmpty, String(cString: source).hasPrefix("## Title") {
    let heading = offsets.first.map { $0 <= 8 } ?? false
    let body = offsets.first.map { 10...40 ~= $0 } ?? false
    let markers = (heading ? ",[0,3,64,\"\"]" : "") + (body ? ",[10,12,64,\"\"]" : "")
    let hidden =
      (heading ? [] : ["[0,3]"]) + (body ? [] : ["[10,12]", "[16,18]", "[19,20]", "[25,40]"])
    return strdup(
      """
      {"p":[[0,8,1,2,0,0],[10,40,0,0,0,0],[42,45,5,0,0,0]],"content":[3,10,45],
       "s":[[12,16,1,""],[20,25,16,"https://e.co"]\(markers)],
       "h":[\(hidden.joined(separator: ","))],"r":[[42,45,3,""]]}
      """)
  }
  guard count == 1 else {
    switch (command, offsets) {
    case ("selection", [0, 3, 8, 13]):
      return strdup("{\"formats\":\"\",\"unavailable\":\"code link\"}")
    case ("selection", [2, 5, 14, 19]):
      return strdup("{\"formats\":\"bold\",\"unavailable\":\"code link\"}")
    case ("bold", [0, 3, 8, 13]):
      return strdup(
        "{\"replacements\":[[0,0,\"**\"],[3,3,\"**\"],[8,8,\"**\"],[13,13,\"**\"]],"
          + "\"selections\":[[2,5],[14,19]]}")
    default: return nil
    }
  }
  switch (command, offsets[0], offsets[1]) {
  case ("selection", 2, 5), ("selection", 1, 5):
    return strdup("{\"formats\":\"\",\"unavailable\":\"code\"}")
  case ("selection", 4, 7), ("selection", 3, 7):
    return strdup("{\"formats\":\"bold\",\"unavailable\":\"\"}")
  case ("bold", 2, 5):
    return strdup("{\"replacements\":[[2,2,\"**\"],[5,5,\"**\"]],\"selections\":[[4,7]]}")
  case ("bold", 1, 5):
    return strdup("{\"replacements\":[[1,1,\"**\"],[5,5,\"**\"]],\"selections\":[[3,7]]}")
  case ("newline", 4, 6):
    return strdup("{\"selections\":[[3,3]],\"replacements\":[[2,8,\"\\n\"]]}")
  case ("paragraph", 7, 7):
    return strdup("{\"selections\":[[9,9]],\"replacements\":[[7,7,\"\\n\\n\"]]}")
  default: return nil
  }
}
func exact_mac_markdown_free(_ result: UnsafeMutablePointer<CChar>) { free(result) }

extension TextAreaProbeMain {
  // One drag over text of both directions can select two ranges.
  @available(iOS 26.0, *)
  static func checkSplitFormatting(_ host: SessionView, _ editor: MarkdownTextArea) {
    let source = "one two three"
    let formatted = "**one** two **three**"
    let split = [NSRange(0..<3), NSRange(8..<13)]
    let id = UInt32(editor.tag)
    let after = [NSRange(2..<5), NSRange(14..<19)]
    func bold() -> UIAction? {
      let menu = host.textView(
        editor, editMenuForTextInRanges: editor.selectedRanges.map { NSValue(range: $0) },
        suggestedActions: [])
      let formats = (menu?.children.last as? UIMenu)?.children ?? []
      check(!formats.contains { $0.title == "Toggle Link" }, "a split selection offered a link")
      return formats.first { $0.title == "Bold" } as? UIAction
    }
    editor.text = source
    editor.undoManager?.removeAllActions()
    editor.selectedRanges = split
    guard let command = bold() else {
      check(false, "a split selection lost Bold")
      return
    }
    check(command.state == .off, "unformatted ranges marked bold")
    editor.selectedRange = NSRange(0..<13)
    UIControl().sendAction(command)
    check(editor.text == source, "stale split command formatted the enclosing range")

    editor.selectedRanges = split
    host.snapshot!.hints[id]!.max_length_plus_one = 15
    UIControl().sendAction(command)
    host.snapshot!.hints[id]!.max_length_plus_one = 0
    check(editor.text == source, "a refused edit produced \(editor.text.debugDescription)")
    check(editor.selectedRanges == split, "a refused edit selected \(editor.selectedRanges)")
    check(editor.undoManager?.canUndo == false, "a refused edit left an undo step")

    let posts = host.posts.count
    UIControl().sendAction(command)
    check(editor.text == formatted, "split Bold produced \(editor.text.debugDescription)")
    check(editor.selectedRanges == after, "split Bold selected \(editor.selectedRanges)")
    check(
      host.posts.count == posts + 1 && host.posts.last?.1 == formatted,
      "split Bold must deliver one complete edit")
    check(bold()?.state == .on, "split Bold lost its active state")
    for _ in 0..<2 {
      editor.undoManager?.undo()
      check(editor.text == source, "one Undo left \(editor.text.debugDescription)")
      check(editor.selectedRanges == split, "Undo selected \(editor.selectedRanges)")
      check(editor.undoManager?.canUndo == false, "split Bold took more than one undo step")
      editor.undoManager?.redo()
      check(editor.text == formatted, "Redo produced \(editor.text.debugDescription)")
      check(editor.selectedRanges == after, "Redo selected \(editor.selectedRanges)")
    }
    editor.undoManager?.removeAllActions()
  }
}

extension TextAreaProbeMain {
  static func checkMarkdownStyle(_ area: MarkdownTextArea) {
    check(MarkdownStyle("bad span", nil) == nil, "accepted reversed span")
    check(MarkdownStyle("bad mark", nil) == nil, "accepted mark past end")
    let source = "## Title\n\n**bold** [label](https://e.co)\n\n---"
    area.textInputHost?.snapshot?.texts[4] = source
    area.textInputHost?.fieldFace(4)
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 20), adjustsFont: false, color: .label, alignment: nil)
    func attribute(_ key: NSAttributedString.Key, _ offset: Int) -> Any? {
      check(
        area.textStorage.length > offset,
        "missing Markdown source at \(offset) in \(area.text.debugDescription)")
      return area.textStorage.attribute(key, at: offset, effectiveRange: nil)
    }
    func color(_ offset: Int) -> UIColor? { attribute(.foregroundColor, offset) as? UIColor }
    func waitForColor(_ offset: Int, _ expected: UIColor) {
      let deadline = Date().addingTimeInterval(3)
      while color(offset) != expected && Date() < deadline {
        RunLoop.main.run(mode: .default, before: deadline)
      }
      check(color(offset) == expected, "wrong Markdown marker at \(offset)")
    }
    func waitForStyle() {
      let deadline = Date().addingTimeInterval(3)
      while area.reading && Date() < deadline {
        RunLoop.main.run(mode: .default, before: deadline)
      }
      check(!area.reading, "Markdown styling did not finish")
    }
    waitForColor(0, .clear)
    check(color(10) == .clear, "blurred bold exposed its marks")
    check((attribute(.font, 3) as? UIFont)?.pointSize == 28, "heading ignored the field size")
    check(
      (attribute(.font, 12) as? UIFont)?.fontDescriptor.symbolicTraits.contains(.traitBold) == true,
      "bold lost its weight")
    check((attribute(.link, 20) as? URL)?.absoluteString == "https://e.co", "missing Markdown link")
    area.layoutIfNeeded()
    var line: UIView? {
      area.subviews.first { $0.backgroundColor == .separator && $0.frame.height == 1 }
    }
    check(attribute(.markdownRule, 42) != nil && (line?.frame.width ?? 0) > 0, "missing divider")
    area.textContainer.lineFragmentPadding = 7
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(line?.frame.minX == area.textContainerInset.left + 7, "divider ignored padding")
    let size = CGSize(width: 500, height: CGFloat.greatestFiniteMagnitude)
    let height = area.sizeThatFits(size).height
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: nil)
    waitForStyle()
    check(area.sizeThatFits(size).height > height, "growing field ignored the new type size")
    check((attribute(.font, 3) as? UIFont)?.pointSize ?? 0 > 33, "heading did not scale")
    check(area.placeholderLabel.font.pointSize == 24, "placeholder kept the old font")
    for alignment: NSTextAlignment in [.right, .center] {
      area.textAlignment = alignment
      area.typingAttributes[.paragraphStyle] = NSParagraphStyle.default
      area.textInputApplyStyle(
        font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: alignment)
      area.text = source
      waitForStyle()
      check(
        (attribute(.paragraphStyle, 3) as? NSParagraphStyle)?.alignment == alignment,
        "Markdown lost alignment \(alignment.rawValue)")
    }
    let snapshot = area.textInputHost!.snapshot!
    let oldStyle = snapshot.styles[4]
    let sizing = snapshot.hints[4]!.content_sizing
    snapshot.hints[4]!.content_sizing = 1
    var row = ExactSceneTextStyle()
    row.line_height_set = 1
    row.line_height = 25
    snapshot.styles[4] = row
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: .left)
    waitForStyle()
    let heading = attribute(.paragraphStyle, 3) as? NSParagraphStyle
    check(
      heading?.minimumLineHeight == 25 && heading?.maximumLineHeight == 0,
      "growing Markdown clamped heading to body height")
    snapshot.styles[4] = oldStyle
    snapshot.hints[4]!.content_sizing = sizing
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: .left)
    waitForStyle()
    let spaced = NSMutableParagraphStyle()
    spaced.lineSpacing = 9
    area.typingAttributes[.paragraphStyle] = spaced
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: nil)
    area.textStorage.addAttribute(.foregroundColor, value: UIColor.red, range: NSRange(0..<1))
    waitForStyle()
    check(
      (attribute(.paragraphStyle, 3) as? NSParagraphStyle)?.lineSpacing == 9,
      "line spacing change lost")
    check(area.becomeFirstResponder(), "Markdown focus")
    area.selectedRange = NSRange(4..<4)
    waitForColor(0, .secondaryLabel)
    area.selectedRange = NSRange(13..<13)
    waitForColor(10, .secondaryLabel)
    check(
      color(0) == .clear && area.selectedRange == NSRange(13..<13),
      "reveal moved the caret or kept the heading open")
    check(area.resignFirstResponder(), "Markdown blur")
    waitForColor(10, .clear)
    check(area.becomeFirstResponder(), "Markdown refocus")
    area.selectedRange = NSRange(13..<13)
    waitForColor(10, .secondaryLabel)
    area.undoManager?.removeAllActions()
    area.insertText("x")
    waitForStyle()
    area.undoManager?.undo()
    waitForStyle()
    check(area.text == source, "repaint changed undo")
    area.selectedRange = NSRange(12..<12)
    waitForStyle()
    area.layoutIfNeeded()
    let y = line?.frame.midY ?? .infinity
    area.setMarkedText("に\nほ", selectedRange: NSRange(3..<3))
    area.layoutIfNeeded()
    check((line?.frame.midY ?? 0) > y, "divider missed candidate line")
    area.textStorage.addAttribute(.underlineStyle, value: 1, range: NSRange(12..<15))
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 19), adjustsFont: false, color: .purple, alignment: .right)
    check(
      area.markedTextRange != nil && attribute(.underlineStyle, 12) as? Int == 1
        && color(12) != .purple && area.font?.pointSize == 24, "restyled marked candidate")
    area.insertText("日")
    waitForStyle()
    check(
      area.markedTextRange == nil && color(3) == .purple && area.font?.pointSize == 19,
      "insertText lost pending style")
    area.text = source
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: .left)
    waitForStyle()
    area.selectedRange = NSRange(45..<45)
    area.textStorage.addAttribute(.foregroundColor, value: UIColor.red, range: NSRange(0..<1))
    area.setMarkedText("に", selectedRange: NSRange(1..<1))
    waitForStyle()
    check(
      area.markedTextRange != nil && color(0) == .red,
      "Markdown repaint interrupted composition")
    let inset = area.textContainerInset
    area.textContainerInset.top += 10
    area.textInputHost?.snapshot?.hints[4]?.markdown = 0
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 24), adjustsFont: false, color: .label, alignment: nil)
    check(area.textContainerInset == inset, "composition skipped padding")
    check(area.markedTextRange != nil && attribute(.link, 20) != nil, "cleared a marked field")
    area.unmarkText()
    waitForStyle()
    check(
      color(0) != .clear && attribute(.link, 20) == nil && line == nil,
      "plain mode retained Markdown attributes")
    let pill = NSAttributedString.Key("ExactFieldAtom")
    area.textStorage.addAttributes([pill: "pill", .kern: 2], range: NSRange(12..<16))
    area.typingAttributes[.kern] = 2
    area.textInputHost?.snapshot?.hints[4]?.markdown = 1
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 20), adjustsFont: false, color: .label, alignment: nil)
    waitForStyle()
    area.textInputHost?.snapshot?.hints[4]?.markdown = 0
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 20), adjustsFont: false, color: .label, alignment: nil)
    check(
      attribute(pill, 12) != nil && attribute(.kern, 12) as? Int == 2,
      "plain mode stripped a pill or its spacing")
    check(area.typingAttributes[.kern] as? Int == 2, "plain mode lost typing spacing")
    area.textInputHost?.snapshot?.hints[4]?.markdown = 1
    area.text = "A\n- [ ] task"
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 20), adjustsFont: false, color: .label, alignment: nil)
    waitForStyle()
    area.selectedRange = NSRange(0..<0)
    area.setMarkedText("に", selectedRange: NSRange(1..<1))
    area.layoutIfNeeded()
    func hasTask() -> Bool { area.subviews.contains { $0.accessibilityLabel == "task" } }
    check(hasTask(), "candidate displaced the task")
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 21), adjustsFont: false, color: .blue, alignment: nil)
    area.setMarkedText("", selectedRange: NSRange(0..<0))
    area.layoutIfNeeded()
    let content = area.textLayoutManager!.textContentManager as! NSTextContentStorage
    let task = area.textContentStorage(content, textParagraphWith: NSRange(2..<12))
    check(hasTask() && task != nil, "empty candidate displaced the task")
    area.unmarkText()
    waitForStyle()
    check(area.font?.pointSize == 21, "empty candidate lost pending style")
    area.setMarkedText("か", selectedRange: NSRange(1..<1))
    area.textInputApplyStyle(
      font: .systemFont(ofSize: 22), adjustsFont: false, color: .orange, alignment: nil)
    check(area.resignFirstResponder(), "Markdown blur after composition")
    waitForStyle()
    check(area.font?.pointSize == 22 && area.markedTextRange == nil, "blur lost pending style")
    if #available(iOS 17, *) {
      area.text = ""
      area.traitOverrides.preferredContentSizeCategory = .large
      area.updateTraitsIfNeeded()
      let body = UIFont.preferredFont(forTextStyle: .body, compatibleWith: area.traitCollection)
      area.textInputApplyStyle(
        font: .boldSystemFont(ofSize: body.pointSize), adjustsFont: true, color: .label,
        alignment: nil)
      area.traitOverrides.preferredContentSizeCategory = .extraExtraExtraLarge
      area.updateTraitsIfNeeded()
      waitForStyle()
      let larger = UIFont.preferredFont(forTextStyle: .body, compatibleWith: area.traitCollection)
      check(
        area.font == UIFont.boldSystemFont(ofSize: larger.pointSize)
          && larger.pointSize > body.pointSize, "Dynamic Type lost body weight or size")
      area.traitOverrides.remove(UITraitPreferredContentSizeCategory.self)
    }
  }
}
