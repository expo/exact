import AppKit
import ExactAppModules

final class AnswerFieldModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [AnswerField.tag: AnswerField.factory { _, events in AnswerField(events: events) }]
  }
}

private final class AnswerField: LocalAnswerField_AnswerField {
  private let field = Editor()
  override var view: NSView { field }
  override var keyView: NSView? { field }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    field.owner = self
    field.usesSingleLineMode = true
  }

  override func update(_ props: Props) {
    if #available(macOS 26.1, *) {
      let shape: NSControl.BorderShape =
        switch props.shape {
        case .automatic: .automatic
        case .capsule: .capsule
        case .roundedRectangle: .roundedRectangle
        }
      if field.borderShape != shape { field.borderShape = shape }
    }
    field.placeholderString = props.placeholder
    field.setAccessibilityLabel(props.placeholder)
    if field.stringValue != props.value, field.editor?.hasMarkedText() != true {
      field.stringValue = props.value
    }
  }

  override func destroy() {
    field.owner = nil
    field.abortEditing()
  }
}

private final class Editor: NSTextField {
  weak var owner: AnswerField?
  var editor: NSTextView? { currentEditor() as? NSTextView }
  private var reported = NSSize.zero

  override func textDidChange(_ notification: Notification) {
    super.textDidChange(notification)
    if editor?.hasMarkedText() != true { try? owner?.emitChanged(stringValue) }
  }

  override func layout() {
    super.layout()
    let size = NSSize(width: bounds.width, height: intrinsicContentSize.height)
    if size.width > 0 && size != reported {
      reported = size
      owner?.events.intrinsicSize(size)
    }
  }
}
