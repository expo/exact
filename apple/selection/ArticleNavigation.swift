import UIKit

@MainActor func articleParagraph(_ host: SessionView, _ id: UInt32) -> Bool {
  guard let scene = host.snapshot, scene.children(id).isEmpty else { return false }
  return scene.readingArticle(id) != nil
}

// Inline controls stay in their label. Give that label its own selection
// interaction instead of joining its text to the other paragraphs.
@MainActor func articleSelection(_ host: SessionView, _ id: UInt32, _ view: UIView) -> Bool? {
  guard let scene = host.snapshot else { return nil }
  guard view is UILabel, scene.node(id)?.kind == SceneKind.text.rawValue,
    scene.readingArticle(id) != nil
  else { return nil }
  return true
}

@MainActor func articleNeighbour(_ host: SessionView?, _ view: UIView, _ offset: Int) -> UIView? {
  guard let host, let scene = host.snapshot, let id = UInt32(exactly: view.tag),
    host.views[id] === view, let article = scene.readingArticle(id)
  else { return nil }
  var neighbour: UIView?
  scene.visitParagraphs(article, from: id, backwards: offset < 0) { node in
    guard let reader = host.views[node], reader.isAccessibilityElement,
      reader.window != nil, !reader.isHidden, !reader.accessibilityElementsHidden
    else { return false }
    neighbour = reader
    return true
  }
  return neighbour
}

@available(iOS 18, *)
extension SelectableParagraph {
  override var accessibilityPreviousTextNavigationElement: Any? {
    get { articleNeighbour(readingHost, self, -1) }
    set { super.accessibilityPreviousTextNavigationElement = newValue }
  }
  override var accessibilityNextTextNavigationElement: Any? {
    get { articleNeighbour(readingHost, self, 1) }
    set { super.accessibilityNextTextNavigationElement = newValue }
  }
}

#if TYPOGRAPHY

  @available(iOS 18, *)
  extension PlainTypographyLabel {
    override var accessibilityPreviousTextNavigationElement: Any? {
      get { articleNeighbour(selectionHost(self), self, -1) }
      set { super.accessibilityPreviousTextNavigationElement = newValue }
    }
    override var accessibilityNextTextNavigationElement: Any? {
      get { articleNeighbour(selectionHost(self), self, 1) }
      set { super.accessibilityNextTextNavigationElement = newValue }
    }
  }
#endif
