import UIKit

@MainActor func listSearchType(_: SessionView, _ hints: ExactSceneFieldHints) -> UIView.Type? {
  hints.editor_events & (1 << 18) != 0 ? ListSearch.self : nil
}

// The scene addresses the editor for focus and value changes. The list lays out
// the whole bar, leaving the editor's frame and delegate to UIKit.
@MainActor func listSearchContainer(_: SessionView, _ view: UIView) -> UIView {
  guard view is UISearchTextField else { return view }
  return sequence(first: view, next: \.superview).first { $0 is ListSearch } ?? view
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

final class ListSearch: UIView, UISearchBarDelegate {
  weak var host: SessionView?
  let bar = UISearchBar()
  private var cancelAction: UIToolbar?
  private var cancelled = false
  private var composition: CFRunLoopObserver?

  // A standalone iPad search bar can report showsCancelButton while UIKit
  // leaves the field at full width and presents no button.
  private func showCancel(_ visible: Bool) {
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

  @objc private func cancel() { searchBarCancelButtonClicked(bar) }

  override func layoutSubviews() {
    super.layoutSubviews()
    let readable = readableContentGuide.layoutFrame
    bar.frame = bounds
    let rtl = effectiveUserInterfaceLayoutDirection == .rightToLeft
    let left = max(0, readable.minX - bounds.minX)
    let right = max(0, bounds.maxX - readable.maxX)
    var trailing = rtl ? left : right
    if let action = cancelAction {
      let width: CGFloat
      if #available(iOS 26, *) {
        width = 56
      } else {
        let font = UIFont.preferredFont(forTextStyle: .body)
        let title = action.items?.first?.title as NSString?
        width = max(80, ceil(title?.size(withAttributes: [.font: font]).width ?? 80) + 32)
      }
      let x = rtl ? readable.minX : readable.maxX - width
      action.frame = CGRect(x: x, y: 0, width: width, height: bounds.height)
      trailing += width
    }
    let margins = NSDirectionalEdgeInsets(
      top: 0, leading: rtl ? right : left, bottom: 0, trailing: trailing)
    if bar.directionalLayoutMargins != margins { bar.directionalLayoutMargins = margins }
  }

  private var owner: SessionView? {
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
    } else if composition == nil {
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
    guard !cancelled, let owner, owner.textInputPermitsEdit(field) else { return }
    cancelled = true
    stopObserving()
    field.unmarkText()
    bar.text = ""
    owner.edit(field)
    field.resignFirstResponder()
  }

  func searchBarSearchButtonClicked(_ bar: UISearchBar) {
    let field = bar.searchTextField
    guard let owner, field.markedTextRange == nil else { return }
    commit()
    if (owner as UITextFieldDelegate).textFieldShouldReturn?(field) == nil {
      field.resignFirstResponder()
    }
  }
}
