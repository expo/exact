import ObjectiveC
import UIKit

@MainActor private final class PageTurn {
  static let key = unsafeBitCast(PageTurn.self, to: UnsafeRawPointer.self)
  weak var marked: UITextView?
  weak var pending: UIView?

  static func held(by host: SessionView) -> PageTurn? {
    objc_getAssociatedObject(host, key) as? PageTurn
  }

  func mark(_ paragraph: UITextView?) {
    if marked !== paragraph {
      marked?.accessibilityTraits.remove(.causesPageTurn)
      marked = paragraph
    }
    if let paragraph, !paragraph.accessibilityTraits.contains(.causesPageTurn) {
      paragraph.accessibilityTraits.insert(.causesPageTurn)
    }
  }
}

extension SessionView {
  override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
    direction == .next && turnPage(from: self)
  }

  fileprivate func nextPageTarget(from source: UIView, in scene: Snapshot) -> ExactSceneNode? {
    guard let target = systemActionTarget(SceneState.pageNext, from: source, in: scene),
      accessState(target.node) & SceneState.ariaDisabled == 0
    else { return nil }
    return target
  }

  fileprivate func turnPage(from source: UIView) -> Bool {
    guard acknowledgement == nil, !applyingRevision, PageTurn.held(by: self)?.pending == nil,
      let scene = snapshot, let target = nextPageTarget(from: source, in: scene)
    else { return false }
    let turn = pageTurn()
    turn.pending = source
    let before = scene.header.revision
    dispatchPress(target.node, generation: target.generation, snapshot: scene)
    // A press that writes nothing has no frame to acknowledge.
    DispatchQueue.main.async { [weak self] in
      if self?.snapshot?.header.revision == before { turn.pending = nil }
    }
    return true
  }

  fileprivate func pageTurn() -> PageTurn {
    if let turn = PageTurn.held(by: self) { return turn }
    let turn = PageTurn()
    objc_setAssociatedObject(self, PageTurn.key, turn, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return turn
  }
}

// UIKit can ask again after scrolling or changing presentations without a new scene.
@MainActor func refreshPageTurn(_ host: SessionView) {
  guard let scene = host.snapshot else { return }
  let covered = coveredControllerRoots(host)
  var last: UITextView?
  for id in scene.order.reversed() {
    guard let text = host.views[id] as? UITextView, text.isSelectable, !text.isEditable,
      text.isAccessibilityElement, text.hasText,
      scene.node(id)?.kind == SceneKind.text.rawValue,
      let window = text.window, text.showsSystemAction(in: window),
      host.accessReachable(id, in: scene, covered: covered)
    else { continue }
    if host.nextPageTarget(from: text, in: scene) != nil { last = text }
    break
  }
  if let last {
    host.pageTurn().mark(last)
  } else {
    PageTurn.held(by: host)?.mark(nil)
  }
}

@MainActor func settlePageTurn(_ host: SessionView, _ accepted: Bool) {
  guard let turn = PageTurn.held(by: host), let source = turn.pending else { return }
  turn.pending = nil
  guard accepted, let front = source.window?.actionContainer, source.isDescendant(of: front) else {
    return
  }
  refreshPageTurn(host)
  postReadingPage(host, .pageScrolled)
}

@MainActor private func postReadingPage(
  _: some UIView, _ notification: UIAccessibility.Notification
) {
  UIAccessibility.post(notification: notification, argument: nil)
}
