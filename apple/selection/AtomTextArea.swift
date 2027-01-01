import UIKit

/// A field that draws and edits each atom as one pill (LLP 1045.000 D5).
class AtomTextArea: AtomTextAreaBase {
  fileprivate let atoms = FieldAtoms()
  private var placed = NSRange(location: 0, length: 0)
  private var placing = false

  override init(frame: CGRect, textContainer: NSTextContainer?) {
    super.init(frame: frame, textContainer: textContainer)
    NotificationCenter.default.addObserver(
      self, selector: #selector(textChanged), name: UITextView.textDidChangeNotification,
      object: self)
  }

  required init?(coder: NSCoder) { nil }

  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    if traitCollection.hasDifferentColorAppearance(comparedTo: previous) {
      textStorage.drawAtomsAgain()
    }
  }

  override var text: String! { didSet { markAtoms() } }

  @objc private func textChanged() { markAtoms() }

  // A composition can end without an edit.
  override func unmarkText() {
    super.unmarkText()
    markAtoms()
  }

  /// Reads the faces of the scene that is shown now.
  func applyAtoms() {
    guard let host = textInputHost, let scene = host.snapshot, let id = UInt32(exactly: tag),
      host.views[id] === self
    else { return }
    atoms.attach(host, self, textLayoutManager?.textContentManager as? NSTextContentStorage)
    let hadAtoms = atoms.enabled
    atoms.read(scene, id)
    if hadAtoms != atoms.enabled, let node = scene.node(id) {
      textDragDelegate = atoms.enabled ? self : nil
      host.syncFieldPaste(self, node.flags)
    }
    markAtoms()
  }

  private func markAtoms() {
    guard markedTextRange == nil, let host = textInputHost, let id = UInt32(exactly: tag) else {
      return
    }
    let hints: ExactSceneFieldHints? = host.snapshot?.row(id, .fieldhints)
    let plain = (hints?.markdown ?? 0) == 0
    atoms.mark(textStorage, plain: plain)
    readPresses(self, atoms, id, plain: plain)
    // A new face can make a pill around the caret.
    _ = placeSelection()
  }

  override var accessibilityValue: String? {
    get {
      FieldAtoms.spoken(textStorage, NSRange(location: 0, length: textStorage.length))
    }
    set { super.accessibilityValue = newValue }
  }

  override func deleteBackward() {
    if markedTextRange == nil,
      let pill = FieldAtoms.beside(selectedRange, forward: false, textStorage)
    {
      selectedRange = pill
      return
    }
    super.deleteBackward()
  }

  /// Moves a selection off the inside of a pill. The answer is true if UIKit reports it again.
  fileprivate func placeSelection() -> Bool {
    let live = selectedRange
    guard !placing, markedTextRange == nil else { return false }
    let next = FieldAtoms.place(live, from: placed, textStorage)
    placed = next
    guard next != live else { return false }
    placing = true
    defer { placing = false }
    selectedRange = next
    return true
  }

  /// Replaces all of a pill that UIKit would edit in part.
  fileprivate func editWhole(_ range: NSRange, _ text: String) -> Bool {
    guard markedTextRange == nil else { return false }
    let whole = FieldAtoms.whole(range, textStorage)
    guard whole != range else { return false }
    guard textInputHost?.textInputPermitsEdit(self, replacing: (whole, text)) == true else {
      return true
    }
    selectedRange = whole
    if text.isEmpty { deleteBackward() } else { insertText(text) }
    return true
  }
}

// A field whose pills hear a press links the concrete overload.
@inline(__always) private func readPresses(
  _: some UIView, _: FieldAtoms, _: UInt32, plain _: Bool
) {}

@MainActor func placeSelection(_ area: SceneTextArea) -> Bool {
  (area as? AtomTextArea)?.placeSelection() == true
}

@MainActor func editWhole(_ area: SceneTextArea, _ range: NSRange, _ text: String) -> Bool {
  (area as? AtomTextArea)?.editWhole(range, text) == true
}

@MainActor func acceptsAtomSource(_ input: TextInputView) -> Bool {
  (input as? AtomTextArea)?.atoms.enabled == true
}

// A drop can name a range other than the current selection.
@MainActor func pillPasteRange(_ input: TextInputView, _ range: NSRange) -> NSRange {
  guard let area = input as? AtomTextArea, area.atoms.enabled, area.markedTextRange == nil else {
    return range
  }
  return FieldAtoms.place(range, from: range, area.textStorage)
}

extension AtomTextArea: UITextDragDelegate {
  private func transfer(_ range: NSRange) -> AtomTransfer? {
    guard markedTextRange == nil, let labels = FieldAtoms.replacingPills(textStorage, range) else {
      return nil
    }
    return AtomTransfer(labels.string, (textStorage.string as NSString).substring(with: range))
  }

  override func copy(_ sender: Any?) {
    guard let selection = transfer(selectedRange) else { return super.copy(sender) }
    _ = selection.write(to: .general)
  }

  override func cut(_ sender: Any?) {
    guard let selection = transfer(selectedRange) else { return super.cut(sender) }
    guard isEditable,
      textInputHost?.textInputPermitsEdit(self, replacing: (selectedRange, "")) == true
    else { return }
    _ = selection.write(to: .general)
    deleteBackward()
  }

  func textDraggableView(
    _ textDraggableView: UIView & UITextDraggable, itemsForDrag request: any UITextDragRequest
  ) -> [UIDragItem] {
    let range = request.dragRange
    let start = offset(from: beginningOfDocument, to: range.start)
    let end = offset(from: beginningOfDocument, to: range.end)
    guard let selection = transfer(NSRange(start..<end)) else { return request.suggestedItems }
    return [selection.dragItem()]
  }
}

extension SessionView {
  func textPasteConfigurationSupporting(
    _ field: any UITextPasteConfigurationSupporting, transform item: any UITextPasteItem
  ) {
    let provider = item.itemProvider
    guard let area = field as? AtomTextArea, area.atoms.enabled,
      provider.hasItemConformingToTypeIdentifier(AtomTransfer.type)
    else { return item.setDefaultResult() }
    provider.loadDataRepresentation(forTypeIdentifier: AtomTransfer.type) { data, _ in
      DispatchQueue.main.async {
        if let data, let source = String(data: data, encoding: .utf8) {
          item.setResult(string: source)
        } else {
          item.setDefaultResult()
        }
      }
    }
  }
}
