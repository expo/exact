import UIKit

@MainActor func listSearchType(_: SessionView, _ hints: ExactSceneFieldHints) -> UIView.Type? {
  hints.editor_events & (1 << 18) != 0 ? ListSearch.self : nil
}

// The scene addresses the editor for focus and value changes. The list lays out
// the whole bar, leaving the editor's frame and delegate to UIKit.
@MainActor func listSearchContainer(_: SessionView, _ view: UIView) -> UIView {
  listSearchBar(view) ?? view
}

@MainActor private func listSearchBar(_ view: UIView) -> ListSearch? {
  guard view is UISearchTextField else { return nil }
  return sequence(first: view, next: \.superview).first { $0 is ListSearch } as? ListSearch
}

@MainActor func listSearchOwner(_ field: UITextField) -> SessionView? {
  listSearchBar(field)?.owner
}

@MainActor func listSearchEditor(_ host: SessionView, _ view: UIView, _ id: UInt32) -> UIView? {
  guard let header = view as? ListSearch else { return nil }
  header.host = host
  header.tag = Int(id)
  header.bar.searchBarStyle = .minimal
  header.bar.delegate = header
  header.addSubview(header.bar)
  // Keep the container alive until the placement pass moves it under the list.
  host.addSubview(header)
  return header.bar.searchTextField
}

@MainActor func listSearchActions(_ host: SessionView, _ element: Any) -> [Any]? {
  guard let field = element as? UISearchTextField, !field.accessibilityElementsHidden,
    let header = listSearchBar(field), header.owner === host
  else { return nil }
  if let toolbar = header.cancelAction { return [field, toolbar] }
  // UIKit owns both the field and the phone's localized Cancel button.
  return header.bar.showsCancelButton ? [header.bar] : nil
}

@MainActor func listSearchList(_ host: SessionView, _ elements: [Any]) -> [Any] {
  elements.flatMap { listSearchActions(host, $0) ?? [$0] }
}

@MainActor func gateListSearch(_: SessionView, _ view: UIView, _ enabled: Bool) {
  guard let header = listSearchBar(view), header.isUserInteractionEnabled != enabled else { return }
  header.isUserInteractionEnabled = enabled
  if !enabled {
    header.bar.searchTextField.resignFirstResponder()
    if header.cancelAction != nil || header.bar.showsCancelButton { header.showCancel(false) }
  }
}

extension SessionView {
  @inline(__always) func reportMarkedSearch<T>(_ field: T) {}
  @inline(__always) func endListComposition<T>(_ field: T, _ id: UInt32, _ value: String) {}
}

final class ListSearch: UIView, UISearchBarDelegate {
  weak var host: SessionView?
  let bar = UISearchBar()
  fileprivate var cancelAction: UIToolbar?
  private var cancelled = false
  private var composition: CFRunLoopObserver?

  // A standalone iPad search bar can report showsCancelButton while UIKit
  // leaves the field at full width and presents no button.
  fileprivate func showCancel(_ visible: Bool) {
    defer { UIAccessibility.post(notification: .layoutChanged, argument: nil) }
    guard traitCollection.userInterfaceIdiom == .pad else {
      bar.setShowsCancelButton(visible, animated: true)
      return
    }
    let previous = cancelAction
    if visible {
      let toolbar = UIToolbar()
      let appearance = UIToolbarAppearance()
      appearance.configureWithTransparentBackground()
      toolbar.standardAppearance = appearance
      toolbar.compactAppearance = appearance
      toolbar.items = [
        UIBarButtonItem(barButtonSystemItem: .cancel, target: self, action: #selector(cancel))
      ]
      toolbar.alpha = 0
      addSubview(toolbar)
      cancelAction = toolbar
    } else {
      cancelAction = nil
    }
    setNeedsLayout()
    UIView.animate(
      withDuration: 0.25,
      animations: {
        previous?.alpha = 0
        self.cancelAction?.alpha = 1
        self.layoutIfNeeded()
      }, completion: { _ in previous?.removeFromSuperview() })
  }

  @objc private func cancel(_ sender: UIBarButtonItem) {
    if sender === cancelAction?.items?.first { searchBarCancelButtonClicked(bar) }
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let readable = readableContentGuide.layoutFrame
    bar.frame = bounds
    let rtl = effectiveUserInterfaceLayoutDirection == .rightToLeft
    let left = max(0, readable.minX - bounds.minX)
    let right = max(0, bounds.maxX - readable.maxX)
    var trailing = rtl ? left : right
    if let action = cancelAction {
      let width = searchActionWidth(action, within: readable.width)
      let x = rtl ? readable.minX : readable.maxX - width
      action.frame = CGRect(x: x, y: 0, width: width, height: bounds.height)
      trailing += width
    }
    let margins = NSDirectionalEdgeInsets(
      top: 0, leading: rtl ? right : left, bottom: 0, trailing: trailing)
    if bar.directionalLayoutMargins != margins { bar.directionalLayoutMargins = margins }
  }

  fileprivate var owner: SessionView? {
    guard let host, host.views[UInt32(clamping: tag)] === bar.searchTextField else { return nil }
    return host
  }

  func searchBarShouldBeginEditing(_ bar: UISearchBar) -> Bool {
    owner?.textInputPermitsEdit(bar.searchTextField) == true
  }

  func searchBarTextDidBeginEditing(_ bar: UISearchBar) {
    guard let owner else { return }
    cancelled = false
    showCancel(true)
    owner.textInputDidBegin(bar.searchTextField)
  }

  func searchBarTextDidEndEditing(_ bar: UISearchBar) {
    showCancel(false)
    commit()
    owner?.textInputDidEnd(bar.searchTextField)
  }

  func searchBar(_ bar: UISearchBar, shouldChangeTextIn range: NSRange, replacementText: String)
    -> Bool
  {
    owner?.textInputPermitsEdit(bar.searchTextField, replacing: (range, replacementText)) == true
  }

  func searchBar(_ bar: UISearchBar, textDidChange _: String) {
    guard !cancelled, let owner else { return }
    if bar.searchTextField.markedTextRange == nil {
      stopObserving()
      owner.edit(bar.searchTextField)
    } else {
      let field = bar.searchTextField
      guard owner.textInputPermitsEdit(field) else { return }
      owner.observeMarkedRange(field as TextInputView)
      owner.reportMarkedSearch(field)
      guard composition == nil else { return }
      // Accepting a candidate can remove the mark without changing the text.
      composition = CFRunLoopObserverCreateWithHandler(
        nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 0
      ) { [weak self] _, _ in self?.commit() }
      CFRunLoopAddObserver(CFRunLoopGetMain(), composition, .commonModes)
    }
  }

  private func commit() {
    guard composition != nil, bar.searchTextField.markedTextRange == nil else { return }
    stopObserving()
    owner?.edit(bar.searchTextField)
  }

  private func stopObserving() {
    composition.map(CFRunLoopObserverInvalidate)
    composition = nil
  }

  deinit { composition.map(CFRunLoopObserverInvalidate) }

  func searchBarCancelButtonClicked(_ bar: UISearchBar) {
    let field = bar.searchTextField
    let id = UInt32(clamping: tag)
    guard !cancelled, let owner, isUserInteractionEnabled, field.isEnabled,
      let scene = owner.snapshot, !scene.fieldInert(id),
      let node = scene.node(id), node.flags & SceneFlag.disabled == 0
    else { return }
    cancelled = true
    stopObserving()
    let editable = owner.textInputPermitsEdit(field)
    owner.discardSearchDraft(field, id)
    owner.endListComposition(field as TextInputView, id, editable ? "" : field.textInputText)
    if editable {
      field.unmarkText()
      bar.text = ""
      owner.edit(field)
    }
    if self.owner === owner { dispatchListCancel(owner, id) }
    field.resignFirstResponder()
  }

  func searchBarSearchButtonClicked(_ bar: UISearchBar) {
    let field = bar.searchTextField
    guard let owner, field.markedTextRange == nil else { return }
    commit()
    if (owner as UITextFieldDelegate).textFieldShouldReturn?(field) != false,
      field.returnKeyType != .next
    {
      field.resignFirstResponder()
    }
  }
}

private func dispatchListCancel(_: some UIView, _: UInt32) {}
