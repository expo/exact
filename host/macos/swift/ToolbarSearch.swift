class MacHeaderSearchCell: NSSearchFieldCell {
  // The first keystroke can precede controlTextDidBeginEditing.
  override func setUpFieldEditorAttributes(_ textObj: NSText) -> NSText {
    let editor = super.setUpFieldEditorAttributes(textObj)
    if let field = controlView as? MacHeaderSearch, let view = editor as? NSTextView {
      MacWritingSettings(field.fieldHints).apply(to: view)
    }
    return editor
  }
}

class MacHeaderSearch: NSSearchField, NSSearchFieldDelegate, MacSingleLine {
  override class var cellClass: AnyClass? {
    get { MacHeaderSearchCell.self }
    set {}
  }

  let selectionWatch = MacFieldSelection()
  let composition = MacComposition()
  weak var owner: SessionView?
  let nodeId: UInt32
  let generation: UInt32
  var writingValue = false
  var leavingFocus = false
  var pendingValue: String?
  var lastAuthoredValue = ""
  var interruptedSelection: NSRange?
  var history = MacFieldHistory()
  var changeOnly = false
  var fieldHints: MacFieldHints? {
    didSet {
      MacWritingSettings(fieldHints).apply(
        to: activeEditor, replacing: MacWritingSettings(oldValue))
    }
  }

  override var isEnabled: Bool {
    willSet { if newValue != isEnabled { newValue ? resumeDraft() : saveInterruptedEdit() } }
  }

  // Disabling the search revokes input. Detaching it also revokes the end of a composition.
  var compositionOwner: SessionView? { owner }

  var host: SessionView? {
    guard let owner, appSearchField(owner, nodeId) === self else { return nil }
    // A preceding blur may replace this field before the new input is sent.
    if owner.fieldFocus?.ending == true {
      owner.flushPendingFocusOut()
      guard appSearchField(owner, nodeId) === self else { return nil }
    }
    return owner
  }

  init(_ owner: SessionView, _ node: ExactSceneNode) {
    self.owner = owner
    nodeId = node.node
    generation = node.generation
    super.init(frame: .zero)
    delegate = self
    setAccessibilityIdentifier(owner.testIds[nodeId] ?? "")
  }

  required init?(coder: NSCoder) { preconditionFailure("create MacHeaderSearch programmatically") }

  // Revoking a target also revokes its focus visit. A late delegate call from a detached
  // field must never end the replacement editor's visit.
  func retireFocus(detaching: Bool = false) {
    stopChoices()
    composition.stop()
    clearVisit()
    // Revise ownership before aborting. AppKit can synchronously call the delegate
    // while this item is still in the toolbar and the node remains valid inline.
    paintMacLine(self, owner: owner, clear: true)
    if detaching { owner = nil }
    if currentEditor() != nil { _ = abortEditing() }
  }

  private func clearVisit() {
    if owner?.fieldFocus?.node == nodeId, owner?.fieldFocus?.generation == generation {
      owner?.fieldFocus = nil
    }
  }

  func undoManager(for view: NSTextView) -> UndoManager? { history.forEditor(view, self) }

  override func performKeyEquivalent(with event: NSEvent) -> Bool {
    pastePlainText(event) || super.performKeyEquivalent(with: event)
  }

  override func becomeFirstResponder() -> Bool {
    guard super.becomeFirstResponder() else { return false }
    lineFocused()
    return true
  }

  func controlTextDidBeginEditing(_ obj: Notification) {
    composition.focus(self, activeEditor)
    host?.deliverFieldFocus(nodeId: nodeId, focused: true)
  }

  func controlTextDidChange(_ obj: Notification) { lineChanged() }
  func controlTextDidEndEditing(_ obj: Notification) {
    if host == nil {
      stopChoices()
      if (window?.toolbar?.items.last as? NSSearchToolbarItem)?.searchField === self {
        clearVisit()
      }
      return
    }
    lineEnded()
  }

  func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
    host != nil && handleLineCommand(sel, in: textView)
  }
}
