import UIKit

extension SelectableParagraph: UITextDragDelegate {
  override func didMoveToWindow() {
    super.didMoveToWindow()
    textDragDelegate = self
  }

  override func copy(_ sender: Any?) {
    guard textStorage.containsAttachments(in: selectedRange) else { return super.copy(sender) }
    _ = AtomTransfer(textStorage, [selectedRange]).write(to: .general)
  }

  func textDraggableView(
    _ textDraggableView: UIView & UITextDraggable, itemsForDrag request: any UITextDragRequest
  ) -> [UIDragItem] {
    let range = request.dragRange
    let start = offset(from: beginningOfDocument, to: range.start)
    let end = offset(from: beginningOfDocument, to: range.end)
    let selected = NSRange(start..<end)
    guard textStorage.containsAttachments(in: selected) else { return request.suggestedItems }
    return [AtomTransfer(textStorage, [selected]).dragItem()]
  }
}
