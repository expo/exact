import UIKit

extension SessionView {
  @objc func textFieldShouldClear(_ field: UITextField) -> Bool {
    textInputPermitsEdit(field)
  }
}

@MainActor func singleLineFieldType(_ view: SessionView, _ node: ExactSceneNode) -> UIView.Type {
  let id = node.node
  if let held = view.views[id] as? UITextField,
    view.isPromptField(id) || nativeSearchField(held) || held.markedTextRange != nil
  {
    return type(of: held)
  }
  if node.flags & SceneFlag.fieldBare == 0,
    let r: ExactSceneFieldHints = view.snapshot?.row(id, .fieldhints), r.search != 0
  {
    return SessionView.PlatformSearchField.self
  }
  return SessionView.PlatformTextField.self
}

// A change in the field hints can replace the view without changing its frame or generation.
@MainActor @discardableResult func prepareFieldTypeSwap(
  _ view: SessionView, _ snapshot: Snapshot, _ id: UInt32,
  _ gates: inout Set<UInt32>, _ geometry: inout [UInt32], _ replaced: inout [UInt32]
) -> String? {
  guard let held = view.views[id] as? UITextField,
    let n = snapshot.node(id), n.kind == SceneKind.field.rawValue,
    n.flags & SceneFlag.fieldMultiline == 0,
    type(of: held) != singleLineFieldType(view, n)
  else { return nil }
  gates.insert(id)
  geometry.append(id)
  replaced.append(id)
  // A field without a value binding has no scene text to restore after removal.
  return view.textInputReadsValue(n.flags) || held.isSecureTextEntry ? nil : held.text
}
