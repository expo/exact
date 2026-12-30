import UIKit

extension SceneContent {
  /// A tab shown for the first time gets its bar after its page has a place. Under a bar as high as
  /// the last tab's, the document ends at its old size and no revision moves the page.
  func followOrigin(_ host: SessionView) {
    guard window != nil, let entry = host.entryByNode[UInt32(clamping: tag)],
      entry.modal_group == 0
    else { return }
    let origin = host.entryContent(entry).origin
    guard origin != pageOrigin else { return }
    guard host.framePage(UInt32(clamping: tag)) else {
      return DispatchQueue.main.async { [weak self] in self?.setNeedsLayout() }
    }
    pageOrigin = origin
  }
}

extension SessionView {
  /// Frames a page again after its bar moved. False while a revision is being applied.
  fileprivate func framePage(_ id: UInt32) -> Bool {
    guard !applyingRevision else { return false }
    UIView.performWithoutAnimation { mount(id, ordering: false) }
    // A page without a view of its own.
    return views[id] != nil || snapshot?.children(id).allSatisfy(framePage) != false
  }
}
