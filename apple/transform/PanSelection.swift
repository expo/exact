import UIKit

// Remember the touched input once. UIKit can select a word after touch-down
// or take over a drag that the card has already started.
@MainActor struct PanSelection {
  private weak var input: UITextInput?

  init() {}

  init(_ pan: LayoutPan, at touched: UIView?) {
    guard let handle = pan.view else { return }
    var current = touched
    while let view = current, view !== handle {
      if let text = view as? UITextView {
        if text.isSelectable && !text.isEditable { input = text }
        return
      }
      if let text = view as? UITextInput {
        if view.interactions.contains(where: {
          ($0 as? UITextInteraction)?.textInteractionMode == .nonEditable
        }) {
          input = text
        }
        return
      }
      current = view.superview
    }
  }

  var active: Bool { input?.selectedTextRange?.isEmpty == false }
}
