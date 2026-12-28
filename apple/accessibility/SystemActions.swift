import UIKit

extension SessionView {
  override func accessibilityPerformMagicTap() -> Bool {
    performSystemAction(SceneState.magicTap, from: self)
  }

  override func accessibilityPerformEscape() -> Bool {
    performSystemAction(SceneState.escapeAction, from: self)
  }

  func performSystemAction(_ action: UInt32, from source: UIView) -> Bool {
    guard session != nil, let scene = snapshot, let window = source.window,
      window.isKeyWindow, var front = window.rootViewController
    else { return false }
    while let next = front.presentedViewController {
      guard !next.isBeingDismissed, !next.isBeingPresented else { return false }
      front = next
    }
    guard let container = front.viewIfLoaded, source.isDescendant(of: container) else {
      return false
    }

    let covered = coveredControllerRoots(self)
    var match: ExactSceneNode?
    for id in scene.all where accessState(id) & action != 0 {
      guard let node = scene.node(id),
        scene.commandTarget(self, id, generation: node.generation) != nil,
        !accessPathHidden(id, in: scene, covered: covered),
        let button = views[id] as? UIControl, button.isEnabled,
        button.isDescendant(of: container), button.showsSystemAction(in: window)
      else { continue }
      guard match == nil else { return false }
      match = node
    }
    guard let match, snapshot === scene else { return false }
    dispatchPress(match.node, generation: match.generation, snapshot: scene)
    return true
  }
}

extension UIControl {
  fileprivate func showsSystemAction(in window: UIWindow) -> Bool {
    var box = bounds
    for view in sequence(first: self as UIView, next: \.superview) {
      if view.isHidden || view.alpha <= 0.01 || view.accessibilityElementsHidden { return false }
      if view.clipsToBounds { box = box.intersection(view.bounds) }
      if view === window { return box.intersects(window.bounds) && !box.isEmpty }
      box = view.convert(box, to: view.superview)
    }
    return false
  }
}
