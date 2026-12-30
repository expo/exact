import UIKit

@MainActor func syncTextAreaFind(_ area: SceneTextArea, enabled: Bool) {
  let hints: ExactSceneFieldHints? =
    enabled ? area.textInputHost?.snapshot?.row(UInt32(clamping: area.tag), .fieldhints) : nil
  let find = (hints?.editor_events ?? 0) & 128 != 0
  guard area.isFindInteractionEnabled != find else { return }
  area.isFindInteractionEnabled = find
}

extension SceneTextArea {
  override func findInteraction(_ interaction: UIFindInteraction, didEnd session: UIFindSession) {
    super.findInteraction(interaction, didEnd: session)
    // UIKit also calls didEnd when a later tap transfers focus to a different field.
    guard interaction.isFindNavigatorVisible, interaction === findInteraction, window != nil,
      isUserInteractionEnabled,
      textInputHost?.views[UInt32(clamping: tag)] === self, !isFirstResponder
    else { return }
    becomeFirstResponder()
  }
}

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
