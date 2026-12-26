import AppKit

@MainActor func answerMacSelection(
  _ host: SessionView, _ ticket: UInt32, _ id: UInt32, _ outcome: String
) {
  let read = { @MainActor [weak host] () -> FieldReading? in
    guard let host, let generation = host.snapshot?.node(id)?.generation,
      let field = appSearchField(host, id) ?? host.views[id]
    else { return nil }
    let area = (field as? SceneTextAreaScroll)?.documentView as? SceneTextAreaView
    guard let draft = (area ?? field) as? MacTextDraft else { return nil }
    let editor = area ?? (field as? NSTextField)?.currentEditor() as? NSTextView
    guard editor?.hasMarkedText() != true,
      var range = editor?.selectedRange() ?? draft.selectionWatch.saved
    else { return nil }
    _ = (editor as? MacSelectionSource)?.sourceForSelection(&range)
    return FieldReading(generation: generation, text: draft.draftText, range: range)
  }
  SelectionResult.answer(outcome, read) { [weak host] value in
    guard let host, !host.retired, let session = host.session else { return true }
    guard let scene = host.snapshot, let root = scene.order.first, let node = scene.node(root)
    else { return false }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: root, generation: node.generation)
    guard
      postAppNativeEventWithRequest(
        session, target, SceneNativeEvent.revealend.rawValue, UInt64(ticket), value, scene)
    else { return false }
    host.take()
    return true
  }
}
