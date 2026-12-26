import AppKit

@MainActor private func textName(_ draft: MacTextDraft?) -> [UInt32]? {
  guard let draft, !(draft is NSSecureTextField),
    let generation = draft.host?.snapshot?.node(draft.nodeId)?.generation
  else { return nil }
  return EditorText.name(draft, draft.nodeId, generation, draft.draftText)
}

@MainActor func macTextChanged(_ watch: MacSelectionWatch) {
  if let draft = watch.draft { EditorText.changed(draft, draft.draftText) }
}

/// The word that a selection event adds for a `TextRange`.
@MainActor func macTextName(_ watch: MacSelectionWatch) -> String {
  textName(watch.draft).map { " #" + RangeCommit.word($0) } ?? ""
}

struct MacRangeCommits {
  private var pending: RangeCommit?

  @MainActor mutating func consume(_ host: SessionView, _ kind: UInt32, _ arg: UInt32) -> Bool {
    RangeCommit.consume(&pending, kind, arg) { answer(host, $0.ticket, commit(host, $0)) }
  }

  @MainActor private func commit(_ host: SessionView, _ commit: RangeCommit) -> String {
    guard !host.retired, let field = appSearchField(host, commit.node) ?? host.views[commit.node],
      let window = macInputWindow(host)
    else { return "stale" }
    let area = (field as? SceneTextAreaScroll)?.documentView as? SceneTextAreaView
    guard let draft = (area ?? field) as? MacTextDraft else { return "stale" }
    // The focus that a line needs would also end the composition of another field.
    let composed = area ?? window.firstResponder as? NSTextView
    guard !draft.composition.active, composed?.hasMarkedText() != true else { return "composing" }
    let text = draft.draftText
    guard let name = textName(draft), name[...] == commit.name else { return "stale" }
    guard let scene = host.snapshot, let node = scene.node(commit.node), draft.isEditable,
      host.acceptsMacEditor(node, scene), node.flags & SceneFlag.fieldReadonly == 0
    else { return "readonly" }
    guard commit.edit(text, selected: NSRange(), singleLine: false) != nil else {
      return "invalid"
    }
    guard commit.replacement != nil else {
      return "current \(RangeCommit.words(commit.range, name))"
    }
    // AppKit gives a line an editor, and with it an undo step, only while it has the focus.
    if area == nil {
      guard host.focusMacNodeById(commit.node, notifyEngine: true) else { return "readonly" }
      guard !host.retired, field.window === window, textName(draft)?[...] == commit.name else {
        return "stale"
      }
    }
    guard let editor = area ?? (field as? NSTextField)?.currentEditor() as? NSTextView,
      let edit = commit.edit(
        text, selected: draft.sourceSelection(editor), singleLine: area == nil)
    else { return "readonly" }
    edit.replaceFocused(host, field, editor)
    return commit.applied(edit, text, draft.draftText, textName(draft))
  }

  /// The edit's own input event is on its way already. Try again while the host cannot post.
  @MainActor private func answer(_ host: SessionView, _ ticket: UInt64, _ value: String) {
    guard !host.retired, let session = host.session else { return }
    if let scene = host.snapshot, let root = scene.order.first, let node = scene.node(root) {
      let target = ExactSceneTarget(
        revision: scene.header.revision, node: root, generation: node.generation)
      let kind = SceneNativeEvent.rangecommit.rawValue
      if postAppNativeEventWithRequest(session, target, kind, ticket, value, scene) {
        return host.take()
      }
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(16)) { [weak host] in
      if let host { answer(host, ticket, value) }
    }
  }
}

extension MacTextDraft {
  fileprivate func sourceSelection(_ editor: NSTextView) -> NSRange {
    var range = editor.selectedRange()
    _ = (editor as? MacSelectionSource)?.sourceForSelection(&range)
    return range
  }
}
