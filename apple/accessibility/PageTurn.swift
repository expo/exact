import ObjectiveC
import UIKit

@MainActor private final class PageTurn {
  static let key = unsafeBitCast(PageTurn.self, to: UnsafeRawPointer.self)
  weak var marked: UIView?
  var pending: Request?

  struct Paragraph: Equatable {
    let node: UInt32
    let generation: UInt32
    let words: String
  }

  final class Request {
    weak var source: UIView?
    let button: UInt32
    let before: [Paragraph]
    enum Press { case requested, queued, finished }
    var press = Press.requested

    init(_ source: UIView, _ button: UInt32, _ before: [Paragraph]) {
      self.source = source
      self.button = button
      self.before = before
    }
  }

  static func held(by host: SessionView) -> PageTurn? {
    objc_getAssociatedObject(host, key) as? PageTurn
  }

  func mark(_ paragraph: UIView?) {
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
    let before = readingPage(source, scene)
    guard !before.isEmpty else { return false }
    let turn = pageTurn()
    let request = PageTurn.Request(source, target.node, before)
    turn.pending = request
    dispatchPress(target.node, generation: target.generation, snapshot: scene)
    if request.press == .requested {
      turn.pending = nil
      return false
    }
    return true
  }

  fileprivate func pageTurn() -> PageTurn {
    if let turn = PageTurn.held(by: self) { return turn }
    let turn = PageTurn()
    objc_setAssociatedObject(self, PageTurn.key, turn, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return turn
  }

  fileprivate func paragraphs(_ scene: Snapshot, _ visit: (ExactSceneNode, UIView) -> Bool) {
    let covered = coveredControllerRoots(self)
    for id in scene.order.reversed() {
      guard let view = views[id], let node = scene.node(id), node.kind == SceneKind.text.rawValue,
        view.isAccessibilityElement, accessReachable(id, in: scene, covered: covered)
      else { continue }
      if let text = view as? UITextView {
        guard text.isSelectable, !text.isEditable, text.hasText else { continue }
      } else if !(view is UILabel && showsSelection(view)) {
        continue
      }
      if visit(node, view) { return }
    }
  }

  // Scrolling a paragraph into view on the same page does not turn it.
  fileprivate func readingPage(_ source: UIView, _ scene: Snapshot) -> [PageTurn.Paragraph] {
    var page = [PageTurn.Paragraph]()
    paragraphs(scene) { node, view in
      if view.isDescendant(of: source) {
        let words = (view as? UITextView)?.text ?? view.accessibilityLabel ?? ""
        page.append(.init(node: node.node, generation: node.generation, words: words))
      }
      return false
    }
    return page
  }
}

// TextSelection supplies the concrete overload for a label with inline controls.
private func showsSelection(_: some UIView) -> Bool { false }

@MainActor func refreshPageTurn(_ host: SessionView) {
  guard let scene = host.snapshot else { return }
  var last: UIView?
  host.paragraphs(scene) { _, view in
    guard let window = view.window, let front = window.actionContainer,
      view.isDescendant(of: front), view.showsSystemAction(in: window)
    else { return false }
    if host.nextPageTarget(from: view, in: scene) != nil { last = view }
    return true
  }
  if let last {
    host.pageTurn().mark(last)
  } else {
    PageTurn.held(by: host)?.mark(nil)
  }
}

// A wake can take a frame before the press runs. The press itself may only start a load.
@MainActor func pagePressCompletion(_ host: SessionView, _ target: ExactSceneTarget)
  -> ((Bool) -> Void)?
{
  guard let request = PageTurn.held(by: host)?.pending,
    request.press == .requested, request.button == target.node
  else { return nil }
  request.press = .queued
  return { [weak host] accepted in
    guard let host, PageTurn.held(by: host)?.pending === request else { return }
    request.press = .finished
    if host.acknowledgement == nil { settlePageTurn(host, accepted) }
  }
}

@MainActor func settlePageTurn(_ host: SessionView, _ accepted: Bool) {
  guard let turn = PageTurn.held(by: host), let request = turn.pending else { return }
  guard accepted, let source = request.source, let front = source.window?.actionContainer,
    source.isDescendant(of: front), let scene = host.snapshot
  else {
    turn.pending = nil
    return
  }
  guard request.press == .finished, host.acknowledgement == nil else { return }
  let page = host.readingPage(source, scene)
  guard !page.isEmpty, page != request.before else { return }
  turn.pending = nil
  postReadingPage(host, source, .pageScrolled)
}

@MainActor func stopPageTurn(_ host: SessionView) {
  guard let turn = PageTurn.held(by: host) else { return }
  turn.mark(nil)
  turn.pending = nil
  objc_setAssociatedObject(host, PageTurn.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor private func postReadingPage(
  _: some UIView, _: UIView, _ notification: UIAccessibility.Notification
) {
  UIAccessibility.post(notification: notification, argument: nil)
}
