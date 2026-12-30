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
