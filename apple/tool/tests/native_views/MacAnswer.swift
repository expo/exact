@main struct CheckAnswers {
  @MainActor static func main() throws {
    guard #available(macOS 26.1, *) else { return }
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 320, height: 180), styleMask: [.titled],
      backing: .buffered, defer: false)
    var measured = CGSize.zero
    var edits = [String]()
    let events = ExactNativeEvents(
      emit: { _, value in edits.append(value) }, onIntrinsicSize: { measured = $0 })
    let widget = AnswerField(events: events)
    let field = widget.view as! NSTextField
    window.contentView!.addSubview(field)
    window.makeKeyAndOrderFront(nil)
    defer {
      widget.destroy()
      window.orderOut(nil)
    }
    for size in [NSControl.ControlSize.small, .regular, .large] {
      field.controlSize = size
      field.font = .systemFont(ofSize: NSFont.systemFontSize(for: size))
      for (name, shape) in [
        ("automatic", NSControl.BorderShape.automatic), ("capsule", .capsule),
        ("rounded-rectangle", .roundedRectangle),
      ] {
        try widget.setProps(["value": "7", "shape": name, "placeholder": "Answer"])
        precondition(field.borderShape == shape && field.placeholderString == "Answer")
        field.setFrameSize(NSSize(width: 240 + CGFloat(size.rawValue), height: 0))
        field.layoutSubtreeIfNeeded()
        precondition(
          measured.width == field.bounds.width
            && measured.height == field.intrinsicContentSize.height)
        field.setFrameSize(measured)
        precondition(window.makeFirstResponder(field))
        let editor = field.currentEditor() as! NSTextView
        let range = NSRange(location: 1, length: 0)
        editor.setSelectedRange(range)
        let box = editor.convert(editor.visibleRect, to: field)
        precondition(box.minX > 0 && box.maxX < field.bounds.width)
        try widget.setProps(["value": "7", "shape": "automatic", "placeholder": "Answer"])
        precondition(field.currentEditor() === editor && editor.selectedRange() == range)
      }
    }
    precondition(edits.isEmpty)
    (field.currentEditor() as! NSTextView).insertText(
      "8", replacementRange: NSRange(location: 1, length: 0))
    precondition(edits.count == 1 && edits[0].contains("78"))
  }
}
