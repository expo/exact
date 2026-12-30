import UIKit

// The scene addresses the editor for binding, focus and accessibility. Mount its
// bar as the row so UIKit owns the Cancel button and the editor's frame.
@MainActor func inlineSearchType(_: SessionView, _ hints: ExactSceneFieldHints) -> UIView.Type? {
  hints.editor_events & 256 != 0 ? InlineSearch.self : nil
}

@MainActor func makeInlineSearch(_ host: SessionView, _ type: UIView.Type) -> UIView? {
  guard type == InlineSearch.self else { return nil }
  let bar = InlineSearch()
  bar.host = host
  bar.searchBarStyle = .minimal
  bar.delegate = bar
  let field = bar.searchTextField
  objc_setAssociatedObject(
    host, Unmanaged.passUnretained(field).toOpaque(), bar, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  return field
}

@MainActor func mountedEditor(_ host: SessionView, _ view: UIView) -> UIView {
  guard view is UISearchTextField else { return view }
  return objc_getAssociatedObject(host, Unmanaged.passUnretained(view).toOpaque()) as? InlineSearch
    ?? view
}

@MainActor func detachInlineSearch(_ host: SessionView, _ view: UIView) -> Bool {
  guard let bar = mountedEditor(host, view) as? InlineSearch else { return false }
  bar.delegate = nil
  bar.removeFromSuperview()
  objc_setAssociatedObject(
    host, Unmanaged.passUnretained(view).toOpaque(), nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  return true
}

private final class InlineSearch: UISearchBar, UISearchBarDelegate {
  weak var host: SessionView?
  private var cancelled = false

  private var owner: SessionView? {
    guard let host, host.views[UInt32(clamping: searchTextField.tag)] === searchTextField else {
      return nil
    }
    return host
  }

  func searchBarShouldBeginEditing(_ bar: UISearchBar) -> Bool {
    guard let host = owner, host.textInputPermitsEdit(searchTextField) else { return false }
    return (host as UITextFieldDelegate).textFieldShouldBeginEditing?(searchTextField) ?? true
  }

  func searchBarTextDidBeginEditing(_ bar: UISearchBar) {
    cancelled = false
    setShowsCancelButton(true, animated: true)
    owner?.textInputDidBegin(searchTextField)
  }

  func searchBarTextDidEndEditing(_ bar: UISearchBar) {
    setShowsCancelButton(false, animated: true)
    owner?.textInputDidEnd(searchTextField)
  }

  func searchBar(_ bar: UISearchBar, shouldChangeTextIn range: NSRange, replacementText: String)
    -> Bool
  {
    owner?.textInputPermitsEdit(searchTextField, replacing: (range, replacementText)) == true
  }

  func searchBar(_ bar: UISearchBar, textDidChange _: String) {
    if !cancelled { owner?.edit(searchTextField) }
  }

  func searchBarSearchButtonClicked(_ bar: UISearchBar) {
    let field = searchTextField
    guard let host = owner, !cancelled, field.markedTextRange == nil else { return }
    if (host as UITextFieldDelegate).textFieldShouldReturn?(field) != false {
      field.resignFirstResponder()
    }
  }

  func searchBarCancelButtonClicked(_ bar: UISearchBar) {
    let field = searchTextField
    let id = UInt32(clamping: field.tag)
    guard !cancelled, let host = owner, host.textInputPermitsEdit(field),
      let target = host.snapshot?.nativeTarget(id)
    else { return }
    // Resigning can synchronously commit marked text, then send another change.
    cancelled = true
    host.forgetMarkedRange(field)
    host.composingFields[id] = nil
    host.dirtyFields[id] = nil
    host.clearUnpostedFieldCapture(field)
    host.fieldCompletion(field, .cancel)
    host.clearTextInputChange(id)
    field.unmarkText()
    field.text = host.fieldValues[id] ?? ""
    host.nativeInput(target, .requestclose, request: 0, value: "")
    field.resignFirstResponder()
  }
}
