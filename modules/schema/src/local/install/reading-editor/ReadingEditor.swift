import ExactAppModules
import Foundation

import enum ExactModules.ModuleCallError

final class ReadingEditorModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Editor.tag: Editor.factory { _, events in Editor(events: events) }]
  }
}

final class Editor: LocalReadingEditor_ReadingEditor {
  private let field = ReadingView.make()
  private lazy var container = field.containerView()
  override var view: ExactNativeView { container }

  #if os(macOS)
    override var keyView: ExactNativeView? { field }
  #endif

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    // Register whole documents so a conversion takes one undo step.
    history.groupsByEvent = false
    field.prepare(self)
  }

  override func update(_ props: Props) throws {
    try receive(props.document)
    editReadingTitle = props.editReadingTitle
    field.setReturnKey(props.returnKey)
  }

  override func perform(_ command: Command) throws {
    guard let before = document, !field.isConverting, untouched == nil, deferred == nil else {
      return
    }
    func match(_ start: Double, _ end: Double) -> Int? {
      before.readings.firstIndex { $0.start == start && $0.end == end }
    }
    var readings = before.readings
    switch command {
    case .addReading(let revision, let start, let end, let reading):
      guard revision == before.revision else { return }
      let index = readings.firstIndex { $0.start >= start } ?? readings.endIndex
      readings.insert(Reading(start: start, end: end, reading: reading), at: index)
    case .correctReading(let revision, let start, let end, let reading):
      guard revision == before.revision, let index = match(start, end),
        readings[index].reading != reading
      else { return }
      readings[index] = Reading(start: start, end: end, reading: reading)
    case .removeReading(let revision, let start, let end):
      guard revision == before.revision, let index = match(start, end) else { return }
      readings.remove(at: index)
    }
    let next = ReadingDocument(text: before.text, readings: readings, revision: before.revision + 1)
    guard next.isValid else { return }
    remember(before, selection: field.selection)
    annotate(next)
    try? emitChanged(next)
  }

  override func destroy() {
    field.owner = nil
    field.storage.delegate = nil
    field.detach()
    history.removeAllActions()
  }

  let history = UndoManager()
  private var document: ReadingDocument?
  private var untouched: (prefix: Int, suffix: Int)?
  private var deferred: ReadingDocument?

  private func receive(_ next: ReadingDocument) throws {
    if let current = deferred ?? document, next.revision <= current.revision { return }
    guard next.isValid else {
      throw ModuleCallError.invalidArgument(
        field: "document",
        detail:
          "Use an integer revision and ordered, nonoverlapping readings on whole characters in UTF-16 offsets."
      )
    }
    if field.isConverting {
      deferred = next
      return
    }
    reset(next)
  }

  private(set) var editReadingTitle = ""
  var selectionVersion = 0

  private func selectedReading(_ range: NSRange) -> ReadingSelection? {
    guard !editReadingTitle.isEmpty, field.owner === self, field.selects(range),
      !field.isConverting, untouched == nil, deferred == nil, let document,
      let span = document.readings.first(where: {
        $0.start == Double(range.location) && $0.end == Double(NSMaxRange(range))
      })
    else { return nil }
    return ReadingSelection(
      revision: document.revision, start: span.start, end: span.end, reading: span.reading)
  }

  func readingAction(_ range: NSRange) -> (() -> Void)? {
    guard let selection = selectedReading(range) else { return nil }
    let version = selectionVersion
    return { [weak self] in
      guard let self, version == self.selectionVersion,
        self.selectedReading(range) == selection
      else { return }
      try? self.emitEditReading(selection)
    }
  }

  private func reset(_ next: ReadingDocument) {
    history.removeAllActions()
    if history.isUndoRegistrationEnabled { history.disableUndoRegistration() }
    display(next, selection: field.selection)
  }

  private func annotate(_ next: ReadingDocument) {
    document = next
    next.annotate(field.storage)
    field.invalidateFit()
  }

  private func display(_ next: ReadingDocument, selection: NSRange) {
    untouched = nil
    deferred = nil
    let textStorage = field.storage
    textStorage.delegate = nil
    field.clearMark()
    if document == nil || !textStorage.string.utf16.elementsEqual(next.text.utf16) {
      field.updateStyle(replacingText: next.text)
    }
    let length = textStorage.length
    field.selection = NSMaxRange(selection) <= length ? selection : NSRange(length..<length)
    annotate(next)
    textStorage.delegate = field
  }

  // A conversion can grow in either direction. Distances from the ends
  // identify its original range even after the candidate changes length.
  func edited(prefix: Int, suffix: Int) {
    field.invalidateFit()
    untouched = (
      min(untouched?.prefix ?? prefix, prefix), min(untouched?.suffix ?? suffix, suffix)
    )
  }

  @discardableResult func commit() -> ReadingDocument? {
    guard !field.isConverting, let before = document else { return nil }
    if let incoming = deferred {
      reset(incoming)
      return incoming
    }
    guard let (prefix, suffix) = untouched else { return before }
    let textStorage = field.storage
    untouched = nil
    let range = NSRange(prefix..<(before.text.utf16.count - suffix))
    if range.length == 0 && textStorage.string.utf16.elementsEqual(before.text.utf16) {
      return before
    }
    let next = before.applying(range, text: textStorage.string)
    remember(before, selection: range)
    textStorage.setAttributes(field.base, range: NSRange(prefix..<(textStorage.length - suffix)))
    annotate(next)
    try? emitChanged(next)
    return next
  }

  private func remember(_ previous: ReadingDocument, selection: NSRange) {
    if !history.isUndoRegistrationEnabled { history.enableUndoRegistration() }
    history.beginUndoGrouping()
    history.registerUndo(withTarget: self) { editor in
      guard let current = editor.document else { return }
      editor.remember(current, selection: editor.field.selection)
      let restored = ReadingDocument(
        text: previous.text, readings: previous.readings,
        revision: (editor.deferred ?? current).revision + 1)
      editor.display(restored, selection: selection)
      try? editor.emitChanged(restored)
    }
    history.endUndoGrouping()
    history.disableUndoRegistration()
  }
}
