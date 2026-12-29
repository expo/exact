import UIKit

extension SessionView {
  /// `line` holds a command, a newline and its argument. Nil leaves the focus where it is.
  func markdownFormat(_ field: any TextInputView, _ line: String) -> (() -> Void)? {
    let words = line.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false)
    guard let area = field as? MarkdownTextArea, area.markdownMode != 0, words.count == 2
    else { return nil }
    let (command, argument) = (String(words[0]), String(words[1]))
    // A block moves only in the editor that already has the focus.
    if argument.isEmpty, let move = area.moveBlock(command) {
      return area.isFirstResponder ? move : nil
    }
    guard area.change(command, argument) != nil else { return nil }
    return { _ = area.applyMarkdown(command, argument) }
  }

  func markdownMenus(_ view: UITextView, _ ranges: [NSRange]) -> [UIMenuElement] {
    guard let area = view as? MarkdownTextArea, let id = UInt32(exactly: area.tag),
      area.textInputHost === self, area.markdownMode != 0,
      let generation = snapshot?.node(id)?.generation, area.ranges == ranges,
      let source = area.text
    else { return [] }
    let current = { [weak self, weak area] () -> MarkdownTextArea? in
      // The field can be recycled or changed while the menu is visible.
      guard let self, let area, area.textInputHost === self, area.editMode != 0,
        area.tag == Int(id), self.snapshot?.node(id)?.generation == generation,
        area.ranges == ranges, area.text?.utf8.elementsEqual(source.utf8) == true
      else { return nil }
      return area
    }
    let selects = ranges.contains { $0.length > 0 }
    let items = (selects ? markdownFormats(source, ranges) : []).map { title, command, checked in
      UIAction(title: title, state: checked ? .on : .off) { _ in
        _ = current()?.applyMarkdown(command)
      }
    }
    return (items.isEmpty ? [] : [UIMenu(title: "Format", children: items)])
      + blockMenu(area, current)
  }

  // BlockMoves.swift takes this over for a plan that moves blocks.
  @inline(__always) private func blockMenu<T>(_: T, _: () -> T?) -> [UIMenu] { [] }
}

// FieldLength.swift takes this over for a plan with `maxlength`.
@inline(__always) private func fieldLimit<T>(_: T) -> Int? { nil }

final class MarkdownTextArea: MarkdownTextAreaBase, MarkdownTaskEditor, NSTextContentStorageDelegate
{
  private var markers: [MarkdownMarker] = []
  private var tasks: [MarkdownTask] = []
  private var taskSyntax = IndexSet()
  private var prefixes: [Int: NSRange] = [:]
  private weak var backing: NSTextContentStorageDelegate?
  private(set) var reading = false
  private var stylesMarkdown: Bool { face != nil }

  override init(frame: CGRect, textContainer: NSTextContainer?) {
    super.init(frame: frame, textContainer: textContainer)
    NotificationCenter.default.addObserver(
      self, selector: #selector(sourceChanged), name: NSTextStorage.didProcessEditingNotification,
      object: textStorage)
  }

  required init?(coder: NSCoder) { nil }

  private var face: (font: UIFont, color: UIColor, paragraph: NSParagraphStyle)?
  private var pendingStyle: (UIFont, Bool, UIColor, NSTextAlignment?)?
  private var generation = 0
  private var ruleLayout: (CGSize, UIEdgeInsets, CGFloat)?
  private var paragraph: NSRange?
  private var rules: [NSRange] = []
  private var dividers: [UIView] = []

  // UIKit reports the first run, which may be a hidden delimiter.
  override var font: UIFont? {
    get { face?.font ?? super.font }
    set { super.font = newValue }
  }
  override var textColor: UIColor? {
    get { face?.color ?? super.textColor }
    set { super.textColor = newValue }
  }

  override func textInputApplyStyle(
    font: UIFont, adjustsFont: Bool, color: UIColor, alignment: NSTextAlignment?
  ) {
    if composing {
      pendingStyle = (font, adjustsFont, color, alignment)
      syncTextAreaLayout()
      return
    }
    pendingStyle = nil
    let enabled = (fieldHints?.markdown ?? 0) != 0
    if !enabled && stylesMarkdown { clearMarkdown() }
    super.textInputApplyStyle(
      font: font, adjustsFont: adjustsFont, color: color, alignment: alignment)
    guard enabled else { return }
    let base = typingAttributes[.paragraphStyle] as? NSParagraphStyle ?? .default
    let style = base.mutableCopy() as! NSMutableParagraphStyle
    style.alignment = alignment ?? textAlignment
    style.maximumLineHeight = 0
    guard face?.font != font || face?.color != color || face?.paragraph != style
    else { return }
    face = (font, color, style)
    placeholderLabel.font = font
    refresh()
  }

  override func textInputResetRecycled() {
    pendingStyle = nil
    if stylesMarkdown { clearMarkdown() }
    undoManager?.removeAllActions(withTarget: self)
    super.textInputResetRecycled()
  }

  private func clearMarkdown() {
    if let face {
      let base: [NSAttributedString.Key: Any] = [
        .font: face.font, .foregroundColor: face.color, .paragraphStyle: face.paragraph,
      ]
      let whole = NSRange(0..<textStorage.length)
      var typing = typingAttributes
      textStorage.beginEditing()
      for key: NSAttributedString.Key in [.link, .strikethroughStyle, .markdownRule, .markdownCode]
      {
        textStorage.removeAttribute(key, range: whole)
        typing[key] = nil
      }
      textStorage.addAttributes(base, range: whole)
      textStorage.endEditing()
      typingAttributes = typing.merging(base) { _, value in value }
    }
    face = nil
    paragraph = nil
    markers = []
    for mark in subviews where mark is MarkdownMarkerView { mark.removeFromSuperview() }
    rules = []
    for line in dividers { line.removeFromSuperview() }
    dividers = []
    taskSyntax = []
    present([])
    for box in boxes { box.removeFromSuperview() }
    backing = nil
  }

  @objc private func sourceChanged() {
    guard textStorage.editedMask.contains(.editedCharacters) else { return }
    if !rules.isEmpty || !markers.isEmpty {
      ruleLayout = nil
      let edit = textStorage.editedRange
      let delta = textStorage.changeInLength
      func shifted(_ rule: NSRange) -> NSRange? {
        if NSMaxRange(rule) <= edit.location { return rule }
        guard rule.location >= NSMaxRange(edit) - delta else { return nil }
        return NSRange(location: rule.location + delta, length: rule.length)
      }
      rules = rules.compactMap(shifted)
      markers = markers.compactMap { marker in
        shifted(marker.range).map { MarkdownMarker(range: $0, quote: marker.quote) }
      }
      setNeedsLayout()
    }
    refresh()
  }

  private var selection: NSRange? {
    guard isEditable, isFirstResponder, NSMaxRange(selectedRange) <= textStorage.length else {
      return nil
    }
    return selectedRange
  }

  private var activeParagraph: NSRange? {
    selection.map { (textStorage.string as NSString).paragraphRange(for: $0) }
  }

  fileprivate func selectionChanged() {
    guard !composing else { return }
    if pendingStyle != nil || (stylesMarkdown && activeParagraph != paragraph) { refresh() }
  }

  override func resignFirstResponder() -> Bool {
    let resigned = super.resignFirstResponder()
    if resigned {
      if composing { unmarkText() }
      selectionChanged()
    }
    return resigned
  }

  // Keep existing checkboxes aligned with the candidate without parsing unfinished text.
  override func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
    let before = candidateRange ?? self.selectedRange
    let length = textStorage.length
    super.setMarkedText(markedText, selectedRange: selectedRange)
    let mark = candidateRange
    if mark == nil { refresh() }
    guard !tasks.isEmpty, mark == nil || mark?.location == before.location else { return }
    let delta = textStorage.length - length
    guard before.length + delta == (mark?.length ?? 0) else { return }
    taskSyntax.remove(integersIn: before.location..<NSMaxRange(before))
    taskSyntax.shift(startingAt: NSMaxRange(before), by: delta)
    let text = textStorage.string as NSString
    present(
      tasks.compactMap { task in
        var prefix = task.prefix
        if prefix.location >= NSMaxRange(before) {
          prefix.location += delta
        } else if NSMaxRange(prefix) > before.location {
          return nil
        }
        let word = NSMaxRange(prefix)
        guard word <= text.length else { return nil }
        var end = 0
        text.getLineStart(nil, end: nil, contentsEnd: &end, for: NSRange(location: word, length: 0))
        let label = MarkdownTask.title(text, word, end, taskSyntax)
        return MarkdownTask(
          prefix: prefix, label: label, checked: task.checked, quoteLength: task.quoteLength)
      })
  }

  override func unmarkText() {
    super.unmarkText()
    refresh()
  }

  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    let resized =
      previous?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory
    if resized, let face {
      let (font, adjusts, color, alignment) =
        pendingStyle
        ?? (face.font, adjustsFontForContentSizeCategory, face.color, face.paragraph.alignment)
      if adjusts {
        let body = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traitCollection)
        textInputApplyStyle(
          font: font.withSize(body.pointSize), adjustsFont: true,
          color: color, alignment: alignment)
      }
    }
    if resized || traitCollection.hasDifferentColorAppearance(comparedTo: previous) {
      refresh()
    }
  }

  private var composing: Bool { markedTextRange != nil }

  private func refresh() {
    generation &+= 1
    guard stylesMarkdown || pendingStyle != nil, !reading else { return }
    reading = true
    Task { @MainActor [weak self] in
      guard let self else { return }
      defer { reading = false }
      while !composing {
        if let (font, adjusts, color, alignment) = pendingStyle {
          textInputApplyStyle(font: font, adjustsFont: adjusts, color: color, alignment: alignment)
        }
        guard stylesMarkdown else { return }
        let revision = generation
        let source = textStorage.string
        let reveal = selection
        let requested = activeParagraph
        paragraph = requested
        let result = await Task.detached(priority: .userInitiated) {
          MarkdownStyle(source, reveal)
        }.value
        guard revision == generation else { continue }
        guard stylesMarkdown, let style = result else { return }
        guard source.utf8.elementsEqual(textStorage.string.utf8), requested == activeParagraph
        else { continue }
        guard !composing, let face else { return }
        taskSyntax = style.taskSyntax
        present(style.tasks)
        style.paint(textStorage, face.font, face.color, face.paragraph) { href in
          guard let url = URL(string: href), let scheme = url.scheme?.lowercased(),
            markdownSchemes.contains(scheme)
          else { return nil }
          return url
        }
        var typing: [NSAttributedString.Key: Any] = [
          .font: face.font, .foregroundColor: face.color, .paragraphStyle: face.paragraph,
        ]
        typing[.kern] = typingAttributes[.kern]
        typingAttributes = typing
        markers = style.markers
        rules = style.rules
        ruleLayout = nil
        setNeedsLayout()
        return
      }
    }
  }

  private func layoutRules() {
    guard stylesMarkdown else { return }
    let padding = textContainer.lineFragmentPadding
    let size = textContainer.size
    let inset = textContainerInset
    if let cached = ruleLayout, cached == (size, inset, padding) { return }
    guard let layout = textLayoutManager, let content = layout.textContentManager else { return }
    ruleLayout = (size, inset, padding)
    MarkdownMarkerView.place(
      markers, in: self, layout: layout, origin: CGPoint(x: inset.left, y: inset.top),
      color: face?.color ?? .label)
    while dividers.count > rules.count { dividers.removeLast().removeFromSuperview() }
    for (index, rule) in rules.enumerated() {
      if index == dividers.count {
        let line = UIView()
        line.isUserInteractionEnabled = false
        line.backgroundColor = .separator
        addSubview(line)
        dividers.append(line)
      }
      let line = dividers[index]
      line.isHidden = true
      guard NSMaxRange(rule) <= textStorage.length,
        let start = content.location(content.documentRange.location, offsetBy: rule.location),
        let end = content.location(start, offsetBy: rule.length),
        let range = NSTextRange(location: start, end: end)
      else { continue }
      var first: CGRect?
      layout.enumerateTextSegments(in: range, type: .standard, options: [.rangeNotRequired]) {
        _, rect, _, _ in
        first = rect
        return false
      }
      guard let rect = first, !rect.isEmpty, !rect.isInfinite, rect.midY.isFinite,
        size.width.isFinite, size.width > 2 * padding
      else { continue }
      line.frame = CGRect(
        x: inset.left + padding, y: inset.top + rect.midY - 0.5,
        width: size.width - 2 * padding, height: 1)
      line.isHidden = false
    }
  }

  private func present(_ found: [MarkdownTask]) {
    guard !tasks.isEmpty || !found.isEmpty else { return }
    guard tasks != found else { return setNeedsLayout() }
    tasks = found
    prefixes = Dictionary(
      uniqueKeysWithValues: found.map {
        ($0.prefix.location, NSRange(location: $0.quoteLength, length: $0.boxRange.length))
      })
    if !composing { installParagraphs(tasksChanged: true) }
    setNeedsLayout()
  }

  // A field can already have a delegate that draws pills. Style its layout copy
  // so typing, copying and composition always use the original source.
  private func installParagraphs(tasksChanged: Bool = false) {
    guard let content = textLayoutManager?.textContentManager as? NSTextContentStorage else {
      return
    }
    if tasks.isEmpty {
      if content.delegate === self { content.delegate = backing }
    } else if content.delegate !== self {
      backing = content.delegate
      content.delegate = self
    } else if !tasksChanged {
      return
    }
    // TextKit may have cached a paragraph while the pill delegate was installed.
    textStorage.edited(.editedAttributes, range: NSRange(0..<textStorage.length), changeInLength: 0)
  }

  func textContentStorage(_ content: NSTextContentStorage, textParagraphWith range: NSRange)
    -> NSTextParagraph?
  {
    let prior = backing?.textContentStorage?(content, textParagraphWith: range)
    guard let marker = prefixes[range.location], NSMaxRange(marker) <= range.length else {
      return prior
    }
    let text = prior?.attributedString ?? textStorage.attributedSubstring(from: range)
    let shown = NSMutableAttributedString(attributedString: text)
    let base = shown.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    let style = (base ?? .default).mutableCopy() as! NSMutableParagraphStyle
    style.fitTask(shown.attributedSubstring(from: NSRange(0..<NSMaxRange(marker))))
    shown.addAttribute(.paragraphStyle, value: style, range: NSRange(0..<shown.length))
    shown.addAttribute(.foregroundColor, value: UIColor.clear, range: marker)
    return NSTextParagraph(attributedString: shown)
  }

  override var isEditable: Bool {
    didSet {
      if oldValue != isEditable { selectionChanged() }
      setNeedsLayout()
    }
  }

  fileprivate var boxes: [TaskButton] { subviews.compactMap { $0 as? TaskButton } }

  override func layoutSubviews() {
    if !tasks.isEmpty { installParagraphs() }
    super.layoutSubviews()
    layoutRules()
    guard !tasks.isEmpty || !boxes.isEmpty, let layout = textLayoutManager else { return }
    let origin = CGPoint(x: textContainerInset.left, y: textContainerInset.top)
    var held = boxes[...]
    for task in tasks {
      guard let frame = task.frame(layout, origin, textContainer.size.width) else { continue }
      let box = held.popFirst() ?? TaskButton(frame: frame)
      if box.frame != frame { box.frame = frame }
      if box.task != task {
        box.task = task
        box.isSelected = task.checked
        box.accessibilityLabel = task.label
        box.accessibilityValue = task.checked ? "Checked" : "Unchecked"
      }
      box.isEnabled = isEditable
      if box.superview == nil { addSubview(box) }
    }
    for box in held { box.removeFromSuperview() }
  }

  override func touchesShouldCancel(in view: UIView) -> Bool {
    view is TaskButton || super.touchesShouldCancel(in: view)
  }

  @discardableResult fileprivate func tick(_ task: MarkdownTask) -> Bool {
    guard let edit = task.toggle(textStorage) else { return false }
    return editMark(edit.span, edit.text.string)
  }

  private var candidateRange: NSRange? {
    guard let mark = markedTextRange else { return nil }
    return NSRange(
      location: offset(from: beginningOfDocument, to: mark.start),
      length: offset(from: mark.start, to: mark.end))
  }

  func replaceMark(_ range: NSRange, with value: String) {
    _ = editMark(range, value)
  }

  // Undo and Redo must ask the current field for permission too.
  private func editMark(_ range: NSRange, _ value: String) -> Bool {
    guard isEditable, stylesMarkdown, let host = textInputHost, host.textInputPermitsEdit(self),
      NSMaxRange(range) <= textStorage.length,
      textStorage.length <= (fieldLimit(fieldHints) ?? Int.max),
      host.textView(self, shouldChangeTextIn: range, replacementText: value)
    else { return false }
    if let marked = candidateRange {
      guard NSIntersectionRange(marked, range).length == 0 else { return false }
      // A storage edit can clear the candidate even in another paragraph.
      let word = (textStorage.string as NSString).substring(with: marked)
      let selection = selectedRange
      delegate = nil
      changeMark(textStorage, undoManager, range, value, marked: marked)
      if markedTextRange == nil {
        undoManager?.disableUndoRegistration()
        selectedRange = marked
        let inside = NSIntersectionRange(selection, marked)
        let offset = min(marked.length, max(0, selection.location - marked.location))
        setMarkedText(word, selectedRange: NSRange(location: offset, length: inside.length))
        undoManager?.enableUndoRegistration()
      }
      if selectedRange != selection { selectedRange = selection }
      delegate = host
      if let index = tasks.firstIndex(where: { NSLocationInRange(range.location, $0.prefix) }) {
        let task = tasks[index]
        tasks[index] = MarkdownTask(
          prefix: task.prefix, label: task.label, checked: value != " ",
          quoteLength: task.quoteLength)
        setNeedsLayout()
      }
    } else {
      changeMark(textStorage, undoManager, range, value)
    }
    host.textInputDidEdit(self)
    return true
  }

  // BlockMoves.swift takes this over for a plan that moves blocks.
  @inline(__always) fileprivate func moveBlock<T>(_: T) -> (() -> Void)? { nil }

  private var fieldHints: ExactSceneFieldHints? {
    UInt32(exactly: tag).flatMap { textInputHost?.snapshot?.row($0, .fieldhints) }
  }

  // The enclosing range of a split selection also covers text that is not selected.
  var ranges: [NSRange] {
    get {
      if #available(iOS 26.0, *) { return selectedRanges }
      return [selectedRange]
    }
    set {
      if #available(iOS 26.0, *) {
        selectedRanges = newValue
      } else if let range = newValue.first {
        selectedRange = range
      }
    }
  }

  fileprivate var markdownMode: UInt32 {
    guard isEditable, markedTextRange == nil, let host = textInputHost,
      host.textInputPermitsEdit(self), let row = fieldHints
    else { return 0 }
    return row.markdown
  }

  var editMode: UInt32 { isFirstResponder ? markdownMode : 0 }

  // Return replaces one range.
  private var activeMode: UInt32 { ranges.count == 1 ? editMode & 3 : 0 }

  // In Markdown both are off unless the app turns them on (`field_hints` in core-plan).
  override func becomeFirstResponder() -> Bool {
    let off = fieldHints?.substitutions_off ?? 0
    smartQuotesType = off & 1 == 0 ? .default : .no
    smartDashesType = off & 2 == 0 ? .default : .no
    let focused = super.becomeFirstResponder()
    if focused { selectionChanged() }
    return focused
  }

  override var keyCommands: [UIKeyCommand]? {
    guard activeMode == 2 else { return super.keyCommands }
    let line = UIKeyCommand(input: "\r", modifierFlags: .shift, action: #selector(softReturn))
    line.wantsPriorityOverSystemBehavior = true
    return (super.keyCommands ?? []) + [line]
  }

  @objc private func softReturn() {
    guard activeMode == 2, !applyMarkdown("newline"),
      // UIKit does not ask about a line that a command inserts.
      delegate?.textView?(self, shouldChangeTextIn: selectedRange, replacementText: "\n") != false
    else { return }
    super.insertText("\n")
  }

  override func insertText(_ text: String) {
    let mode = text == "\n" ? activeMode : 0
    if mode != 0 && applyMarkdown(mode == 2 ? "paragraph" : "newline") { return }
    super.insertText(text)
  }

  // UIKit owns plain newlines.
  fileprivate func applyMarkdown(_ command: String, _ argument: String? = nil) -> Bool {
    change(command, argument).map(apply) ?? false
  }

  /// Nil if the command changes nothing here.
  fileprivate func change(_ command: String, _ argument: String?) -> MarkdownEdit? {
    markdownEdit(textStorage, ranges, command, argument).flatMap { fits($0) ? $0 : nil }
  }

  // Cutting an edit to maxlength could leave half a marker.
  func fits(_ edit: MarkdownEdit) -> Bool {
    guard let limit = fieldLimit(fieldHints) else { return true }
    return textStorage.length - edit.span.length + edit.text.length <= limit
  }

  // One replacement gives list renumbering a single Undo step.
  func apply(_ edit: MarkdownEdit) -> Bool {
    // An edit that the field refuses must not leave an undo step.
    guard
      delegate?.textView?(
        self, shouldChangeTextIn: edit.span, replacementText: edit.text.string) != false
    else { return false }
    func select(_ area: MarkdownTextArea, _ ranges: [NSRange]) { area.ranges = ranges }
    undoMarkdown(undoManager, self, ranges, edit.selections, select) {
      selectedRange = edit.span
      if edit.text.length == 0 {
        deleteBackward()
      } else {
        super.insertText(edit.text.string)
      }
    }
    ranges = edit.selections
    return true
  }
}

private final class TaskButton: UIButton {
  var task: MarkdownTask?
  override init(frame: CGRect) {
    super.init(frame: frame)
    setImage(UIImage(systemName: "circle"), for: .normal)
    setImage(UIImage(systemName: "checkmark.circle.fill"), for: .selected)
    if #available(iOS 17, *) {
      accessibilityTraits.insert(.toggleButton)
    } else {
      accessibilityHint = "Checkbox"
    }
    addTarget(self, action: #selector(tick), for: .touchUpInside)
  }

  required init?(coder: NSCoder) { nil }

  @objc private func tick() {
    if let task { (superview as? MarkdownTextArea)?.tick(task) }
  }

  override func accessibilityActivate() -> Bool {
    guard isEnabled, let task, let area = superview as? MarkdownTextArea else { return false }
    return area.tick(task)
  }
}

@MainActor func taskElements(_ host: SessionView, _ id: UInt32) -> [Any]? {
  guard let area = host.views[id] as? MarkdownTextArea else { return nil }
  let boxes = area.boxes
  return boxes.isEmpty ? nil : boxes
}

@MainActor func withTaskBoxes(_ content: [Any]) -> [Any] {
  content.flatMap { element -> [Any] in
    guard let area = element as? MarkdownTextArea else { return [element] }
    return [element] + area.boxes
  }
}

@MainActor func markdownSelectionChanged(_ area: SceneTextArea) {
  (area as? MarkdownTextArea)?.selectionChanged()
}
