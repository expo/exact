import UIKit

@MainActor struct PanSelection {
  // Capture the input at touch-down. A long press can change its range before the first move.
  private weak var input: UITextInput?
  var active: Bool { input?.selectedTextRange?.isEmpty == false }

  init() {}

  init(_ pan: LayoutPan, at touched: UIView?) {
    let handle = pan.view
    var current = touched
    while let view = current, view !== handle {
      current = view.superview
      guard let text = view as? UITextInput else { continue }
      let readOnly =
        (view as? UITextView).map { $0.isSelectable && !$0.isEditable }
        ?? view.interactions.contains {
          ($0 as? UITextInteraction)?.textInteractionMode == .nonEditable
        }
      if readOnly { input = text }
      return
    }
  }
}
