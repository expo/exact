import UIKit

extension ScreenController {
  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    // UIKit's Find command otherwise dismisses the navigator with the composition still active.
    guard presses.count == 1, let press = presses.first, press.key?.keyCode == .keyboardEscape,
      let query = press.responder as? UITextField, let mark = query.markedTextRange,
      sessions.contains(where: { host in
        host.views.values.contains {
          ($0 as? SceneTextArea)?.findInteraction?.isFindNavigatorVisible == true
        }
      })
    else { return super.pressesBegan(presses, with: event) }
    query.replace(mark, withText: "")
    query.unmarkText()
  }
}
