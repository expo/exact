private func macMarkdownURL(_ href: String) -> URL? {
  guard let url = URL(string: href), let scheme = url.scheme?.lowercased(),
    ["$schemes"].contains(scheme)
  else { return nil }
  return url
}

func macMarkdownCommand(_ key: String) -> String? {
  switch key {
  case "b": return "bold"
  case "i": return "italic"
  case "k": return "link"
  default: return nil
  }
}

func macEditsMarkdown(_ editor: NSTextView?) -> Bool {
  guard let area = editor as? SceneTextAreaView else { return false }
  return area.isEditable && area.formatting != nil
}

/// Text of both directions can give one drag several ranges.
@MainActor func macRanges(_ view: NSTextView) -> [NSRange] {
  view.selectedRanges.map(\.rangeValue)
}

/// `line` holds a command, a newline and its argument. Nil leaves the focus where it is.
@MainActor func macMarkdownFormat(_ field: NSView, _ line: String) -> (() -> Void)? {
  let words = line.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false)
  guard let area = (field as? SceneTextAreaScroll)?.textArea, words.count == 2,
    area.isEditable, !area.hasMarkedText(),
    let editor = area.formatting as? MacMarkdownEditor, let storage = area.textStorage
  else { return nil }
  let (command, argument) = (String(words[0]), String(words[1]))
  // A block moves only in the editor that already has the focus.
  if argument.isEmpty, let move = editor.moveBlock(command) {
    return area.window?.firstResponder === area ? move : nil
  }
  guard let edit = markdownEdit(storage, macRanges(area), command, argument),
    fitsLength(area, edit.text, edit.span)
  else { return nil }
  return { _ = editor.edit(command, argument) }
}

@inline(__always) private func markAtoms<T>(_: T) {}

@MainActor final class MacMarkdownEditor: NSObject, SceneAreaFormatting {
  // BlockMoves.swift takes this over for a plan that moves blocks.
  @inline(__always) fileprivate func moveBlock<T>(_: T) -> (() -> Void)? { nil }
  @inline(__always) private func offerMoves<T>(_ menu: T) {}
  // BlockHandle.swift takes this over for a plan that shows handles.
  @inline(__always) private func showHandle<T>(_: T) {}

  private(set) weak var area: SceneTextAreaView?
  private var paragraphs = false
  /// `-exact-block-handles` offers block moves to a person.
  private(set) var moves = false {
    didSet { if moves != oldValue { showHandle(self) } }
  }
  private var pending = false
  private var generation = 0
  private var paragraph: NSRange?
  private var presented: (String, MarkdownStyle)?

  static func configure(
    _ area: SceneTextAreaView, _ font: NSFont, _ color: NSColor, enabled: Bool,
    paragraphs: Bool = false, moves: Bool = false
  ) {
    // A binding can change the editor mode without moving the first responder.
    defer {
      if area.window?.firstResponder === area, let window = area.host?.window as? ExactWindow {
        syncAppEditorKeys(window)
      }
    }
    let current = area.formatting as? MacMarkdownEditor
    if enabled, let current {
      (current.paragraphs, current.moves) = (paragraphs, moves)
      if area.authoredStyle?.font != font || area.authoredStyle?.color != color {
        area.authoredStyle = (font, color)
        // Appearance changes must repaint the same frame, even before the parser runs again.
        if !area.hasMarkedText(), let (source, style) = current.presented,
          source.utf8.elementsEqual(area.string.utf8)
        {
          current.paint(style)
          area.needsLayout = true
        } else {
          current.refresh()
        }
      }
      return
    }
    if let current {
      current.moves = false
      (area as? MacMarkdownArea)?.expandImages()
      area.delegate = nil
      area.formatting = nil
      (area as? MacTaskArea)?.markers = []
      (area as? MacTaskArea)?.tasks = []
      let base: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
      if let storage = area.textStorage {
        storage.setAttributes(base, range: NSRange(location: 0, length: storage.length))
      }
      area.typingAttributes = base
      area.needsDisplay = true
    }
    area.applyPlainStyle(font, color)
    if enabled {
      let editor = MacMarkdownEditor()
      editor.area = area
      (editor.paragraphs, editor.moves) = (paragraphs, moves)
      area.formatting = editor
      (area as? MacMarkdownArea)?.collapseImages()
      area.delegate = editor
      editor.refresh()
    }
  }

  private func selection(_ area: SceneTextAreaView) -> NSRange? {
    area.isEditable && area.window?.firstResponder === area ? area.selectedRange() : nil
  }

  func textViewDidChangeSelection(_ notification: Notification) {
    guard let area, !area.hasMarkedText(), !area.writingValue else { return }
    let next = selection(area).map { (area.string as NSString).paragraphRange(for: $0) }
    if next != paragraph { refresh() }
  }

  // Coalesce typing and selection notifications. Keep only one parser job in flight.
  func refresh() {
    if let area { markAtoms(area) }
    generation &+= 1
    guard !pending else { return }
    pending = true
    Task { @MainActor [weak self] in
      guard let self else { return }
      defer { self.pending = false }
      while let area = self.area, area.formatting === self {
        let version = self.generation
        let source = area.string
        let selection = self.selection(area)
        self.paragraph = selection.map { (source as NSString).paragraphRange(for: $0) }
        let result = await Task.detached(priority: .userInitiated) {
          MarkdownStyle(source, selection)
        }.value
        guard area.formatting === self, let style = result else { return }
        if version != self.generation || !source.utf8.elementsEqual(area.string.utf8) { continue }
        (area as? MacTaskArea)?.tasks = style.tasks
        guard !area.hasMarkedText() else { return }
        if self.presented?.1.rules != style.rules || self.presented?.1.code != style.code {
          area.needsDisplay = true
        }
        (area as? MacTaskArea)?.markers = style.markers
        self.presented = (source, style)
        self.paint(style)
        return
      }
    }
  }

  func renderedSelection(_ range: NSRange) -> NSAttributedString? {
    guard let storage = area?.textStorage,
      let style = MarkdownStyle(storage.string, nil)
    else { return nil }
    let copy = NSMutableAttributedString(attributedString: storage)
    paint(style, copy: copy)
    return copy.attributedSubstring(from: range)
  }

  private func paint(_ style: MarkdownStyle, copy: NSMutableAttributedString? = nil) {
    guard let area, let (font, color) = area.authoredStyle,
      let storage = copy ?? area.textStorage
    else { return }
    let base: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
    style.paint(
      storage, font, color, area.defaultParagraphStyle ?? .default, live: copy == nil,
      url: macMarkdownURL)
    if copy == nil {
      var typing = base
      keepMacTypingStyle(area, &typing)
      area.typingAttributes = typing
    }
  }

  func handle(_ event: NSEvent) -> Bool {
    guard !event.modifierFlags.contains(.shift), let key = event.charactersIgnoringModifiers,
      let command = macMarkdownCommand(key.lowercased())
    else { return false }
    return edit(command)
  }

  func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
    let key = (textView as? MacMarkdownArea)?.editingKey
    guard selector == #selector(NSResponder.insertNewline(_:)), key?.marked != true else {
      return false
    }
    return edit(paragraphs && key?.shifted != true ? "paragraph" : "newline")
  }

  func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
    guard view.isEditable, !view.hasMarkedText() else { return menu }
    let facts = runMarkdown(view.string, macRanges(view), "selection")
    let blocked = (facts?["unavailable"] as? String)?.split(separator: " ") ?? []
    let formats = NSMenu(title: "Format")
    formats.autoenablesItems = false
    for (title, command) in [
      ("Bold", "bold"), ("Italic", "italic"), ("Toggle Link", "link"), ("Strikethrough", "strike"),
      ("Inline Code", "code"),
      ("Heading", "heading"), ("Bulleted List", "bullet"), ("Numbered List", "ordered"),
      ("Checklist", "task"), ("Toggle Task", "toggleTask"), ("Quote", "quote"),
      ("Code Block", "codeblock"), ("Indent", "indent"), ("Outdent", "outdent"),
    ] {
      let item = formats.addItem(
        withTitle: title, action: #selector(formatText(_:)), keyEquivalent: "")
      item.target = self
      item.representedObject = command
      item.isEnabled = !blocked.contains(Substring(command))
    }
    menu.addItem(.separator())
    menu.addItem(withTitle: formats.title, action: nil, keyEquivalent: "").submenu = formats
    offerMoves(menu)
    return menu
  }

  @objc private func formatText(_ item: NSMenuItem) {
    if let name = item.representedObject as? String { _ = edit(name) }
  }

  /// The area whose text a command can change now.
  var editable: SceneTextAreaView? {
    guard let area, area.isEditable, !area.hasMarkedText(), !area.writingValue,
      area.window?.firstResponder === area
    else { return nil }
    return area
  }

  fileprivate func edit(_ command: String, _ argument: String? = nil) -> Bool {
    guard let area = editable, let storage = area.textStorage,
      let edit = markdownEdit(storage, macRanges(area), command, argument)
    else { return false }
    let line = command == "newline" || command == "paragraph"
    return apply(edit, to: area, as: line ? "insertLineBreak" : "insertReplacementText")
  }

  // Apply even a multi-line list renumbering as one native edit and one undo step.
  func apply(
    _ edit: MarkdownEdit, to area: SceneTextAreaView, as kind: String = "insertReplacementText"
  ) -> Bool {
    guard fitsLength(area, edit.text, edit.span) else { return false }
    func select(_ area: SceneTextAreaView, _ ranges: [NSRange]) {
      area.setSelectedRanges(
        ranges.map { NSValue(range: $0) }, affinity: .downstream, stillSelecting: false)
    }
    area.breakUndoCoalescing()
    // The command selects inside its replacement. Publish after that selection settles.
    area.writingValue = true
    undoMarkdown(area.undoManager, area, macRanges(area), edit.selections, select) {
      area.insertText(edit.text, replacementRange: edit.span)
    }
    select(area, edit.selections)
    area.writingValue = false
    area.publishEdit(kind, data: edit.text.string)
    area.breakUndoCoalescing()
    return true
  }
}

private final class MacTaskBox: NSButton {
  var task: MarkdownTask?

  override init(frame: NSRect) {
    super.init(frame: frame)
    setButtonType(.switch)
    setAccessibilityRole(.checkBox)
    title = ""
    refusesFirstResponder = true
    target = self
    action = #selector(tick)
  }

  required init?(coder: NSCoder) { nil }

  private func checkColor(_ tint: NSColor) -> NSColor {
    guard let space = CGColorSpace(name: CGColorSpace.linearSRGB),
      let linear = NSColorSpace(cgColorSpace: space), let rgb = tint.usingColorSpace(linear)
    else { return .white }
    let luminance =
      0.2126 * rgb.redComponent + 0.7152 * rgb.greenComponent + 0.0722 * rgb.blueComponent
    return luminance > 0.179 ? .black : .white
  }

  // AppKit always paints a switch with the system accent.
  override func draw(_ dirtyRect: NSRect) {
    guard state == .on, let tint = contentTintColor,
      let image = NSImage(systemSymbolName: "checkmark.square.fill", accessibilityDescription: nil)?
        .withSymbolConfiguration(.init(paletteColors: [checkColor(tint), tint]))
    else { return super.draw(dirtyRect) }
    let size = min(18, bounds.width, bounds.height)
    let rect = NSRect(
      x: bounds.midX - size / 2, y: bounds.midY - size / 2, width: size, height: size)
    image.draw(in: rect, from: .zero, operation: .sourceOver, fraction: isEnabled ? 1 : 0.5)
  }

  @objc private func tick() {
    guard let task, let area = superview as? MacTaskArea else { return }
    // A refused edit leaves the control in the state of its source.
    state = task.checked ? .on : .off
    _ = area.tick(task)
  }

  override func accessibilityPerformPress() -> Bool {
    guard isEnabled, let task, let area = superview as? MacTaskArea else { return false }
    return area.tick(task)
  }
}

class MacTaskArea: MacMarkdownArea, MarkdownTaskEditor {
  var markers: [MarkdownMarker] = [] { didSet { needsLayout = true } }
  var tasks: [MarkdownTask] = [] { didSet { if oldValue != tasks { needsLayout = true } } }

  override var isEditable: Bool { didSet { if oldValue != isEditable { needsLayout = true } } }

  private var boxes: [MacTaskBox] { subviews.compactMap { $0 as? MacTaskBox } }

  override func layout() {
    super.layout()
    guard let layout = textLayoutManager, let container = textContainer else { return }
    MarkdownMarkerView.place(
      markers, in: self, layout: layout, origin: textContainerOrigin,
      color: authoredStyle?.color ?? .labelColor)
    let tint = host?.snapshot.flatMap { macButtonAccent($0, nodeId) }
      .map { macCaptionColor($0.light, $0.dark) }
    var held = boxes[...]
    for task in tasks {
      guard let frame = task.frame(layout, textContainerOrigin, container.size.width) else {
        continue
      }
      let box = held.popFirst() ?? MacTaskBox(frame: frame)
      if box.frame != frame { box.frame = frame }
      if box.task != task {
        box.task = task
        box.setAccessibilityLabel(task.label)
        box.state = task.checked ? .on : .off
        box.setAccessibilityValue(NSNumber(value: task.checked))
      }
      if box.contentTintColor != tint {
        box.contentTintColor = tint
        box.needsDisplay = true
      }
      box.isEnabled = isEditable
      if box.superview == nil { addSubview(box) }
    }
    for box in held { box.removeFromSuperview() }
  }

  override func accessibilityChildren() -> [Any]? {
    let children = super.accessibilityChildren() ?? []
    return children + boxes.filter { box in !children.contains { $0 as AnyObject === box } }
  }

  override func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
    super.setMarkedText(string, selectedRange: selectedRange, replacementRange: replacementRange)
    formatting?.refresh()
  }

  fileprivate func tick(_ task: MarkdownTask) -> Bool {
    guard isEditable, !writingValue, formatting != nil, let storage = textStorage,
      let host, host.mounts(self), let scene = host.snapshot, let node = scene.node(nodeId),
      host.acceptsMacEditor(node, scene), let edit = task.toggle(storage),
      fitsLength(self, edit.text, edit.span)
    else { return false }
    let marked = markedRange()
    guard !hasMarkedText() || NSIntersectionRange(marked, edit.span).length == 0 else {
      return false
    }
    breakUndoCoalescing()
    writingValue = true
    replaceMark(edit.span, with: edit.text.string)
    writingValue = false
    breakUndoCoalescing()
    if hasMarkedText() {
      formatting?.refresh()
      if !changeOnly, host.deliverMarked(self, node.generation, editSource) {
        lastAuthoredValue = editSource
        pendingValue = nil
      }
    } else {
      publishEdit("insertReplacementText", data: edit.text.string)
      if changeOnly && window?.firstResponder !== self { _ = commitDraft(to: host, id: nodeId) }
    }
    return true
  }

  func replaceMark(_ range: NSRange, with value: String) {
    guard let storage = textStorage else { return }
    let marked = markedRange()
    let selected = selectedRange()
    let candidate = hasMarkedText() ? storage.attributedSubstring(from: marked) : nil
    changeMark(storage, undoManager, range, value)
    // AppKit clears the marked range even for a replacement in another paragraph.
    if let candidate, !hasMarkedText() {
      let inside = NSRange(location: selected.location - marked.location, length: selected.length)
      editorUndo.disableUndoRegistration()
      super.setMarkedText(candidate, selectedRange: inside, replacementRange: marked)
      editorUndo.enableUndoRegistration()
    }
  }
}
