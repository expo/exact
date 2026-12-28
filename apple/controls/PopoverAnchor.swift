import UIKit

@MainActor func anchoredPanel(_: ExactSceneDialog) -> AnchoredPanel { NamedPanel() }

/// A panel beside the box that its `position-anchor` names. The button keeps the actions and the
/// focus, and it takes over the place when the box is gone.
final class NamedPanel: AnchoredPanel {
  var button: SheetOpener?
  var standsAtBox = false

  private var host: SessionView? { (viewIfLoaded as? SceneContent)?.host }
  var buttonView: UIView? { host.flatMap { button?.view(in: $0) } }

  /// The view that holds the box and the part of the box that shows in `container`. A box that only
  /// lays out its children has no view of its own.
  func box(in container: UIView) -> (view: UIView, shown: CGRect)? {
    host.flatMap { namedBox($0, UInt32(view.tag), container) }
  }

  func leaveBox() {
    guard standsAtBox, !isBeingDismissed, let popover = popoverPresentationController,
      popover.containerView != nil, let container = popover.sourceView, box(in: container) == nil
    else { return }
    standsAtBox = false
    if let buttonView,
      DialogHost.visibleRect(buttonView.bounds, of: buttonView, in: container) != nil
    {
      follow(popover, buttonView, container)
    } else {
      DialogHost.centerPopover(popover, in: container)
    }
  }
}

/// The view that the panel follows at first: the box if it shows, else the button.
@MainActor func popoverAnchor(
  _: DialogHost, _ controller: UIViewController, _ opener: SheetOpener?, _ container: UIView
) -> UIView? {
  guard let panel = controller as? NamedPanel else { return nil }
  (panel.button, panel.standsAtBox) = (opener, false)
  return panel.box(in: container)?.view ?? panel.buttonView
}

@MainActor func attachNamedBox(
  _ popover: UIPopoverPresentationController, in container: UIView
) -> Bool {
  guard let panel = popover.presentedViewController as? NamedPanel,
    panel.standsAtBox || popover.containerView == nil
  else { return false }
  guard !panel.isBeingDismissed, let shown = panel.box(in: container)?.shown else {
    return panel.standsAtBox
  }
  panel.standsAtBox = true
  popover.sourceItem = nil
  popover.sourceView = container
  popover.sourceRect = shown
  return true
}

/// A revision can move, replace or remove the box without moving a view that is watched.
@MainActor func followNamedBox(_ panel: AnchoredPanel) {
  guard let panel = panel as? NamedPanel, panel.standsAtBox,
    let popover = panel.popoverPresentationController, popover.containerView != nil,
    let container = popover.sourceView
  else { return }
  if let box = panel.box(in: container) {
    panel.follow(popover, box.view, container)
  } else {
    // The app can close the panel in the turn that removes the box. The panel then stays put.
    DispatchQueue.main.async { [weak panel] in panel?.leaveBox() }
  }
}

@MainActor
private func namedBox(_ host: SessionView, _ id: UInt32, _ container: UIView)
  -> (view: UIView, shown: CGRect)?
{
  guard
    let part: ExactSceneDialogPart = host.snapshot?.row(id, .dialogpart),
    part.part == 5,
    let (holder, frame) = host.views[part.owner].map({ ($0, $0.bounds) })
      ?? host.placement(part.owner),
    let (shown, _) = DialogHost.visibleRect(frame, of: holder, in: container)
  else { return nil }
  return (holder, shown)
}

// A button can stay mounted while its named box moves or disappears.
@MainActor
private final class MenuAnchors {
  static let key = unsafeBitCast(MenuAnchors.self, to: UnsafeRawPointer.self)
  let controls = NSHashTable<UIControl>.weakObjects()
}

@MainActor func trackMenuAnchor(_ host: SessionView, _ control: UIControl) {
  let key = MenuAnchors.key
  let anchors = objc_getAssociatedObject(host, key) as? MenuAnchors ?? MenuAnchors()
  anchors.controls.add(control)
  objc_setAssociatedObject(host, key, anchors, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func placeMenuAnchors(
  _ host: SessionView, _ place: (UIControl, UInt32, CGRect?) -> Void
) {
  guard let anchors = objc_getAssociatedObject(host, MenuAnchors.key) as? MenuAnchors
  else { return }
  for control in anchors.controls.allObjects {
    guard let id = UInt32(exactly: control.tag), host.views[id] === control,
      let binding: ExactSceneInvocation = host.snapshot?.row(id, .invocation), binding.command == 6
    else {
      anchors.controls.remove(control)
      continue
    }
    place(control, id, namedBox(host, binding.target, host)?.shown)
  }
}
