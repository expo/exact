import UIKit

extension DialogHost {
  struct DialogRect {
    let box: CGRect
    init?(_ pointer: UnsafePointer<Double>?) {
      guard let p = pointer else { return nil }
      box = CGRect(x: p[0], y: p[1], width: p[2], height: p[3])
    }
  }
}

@MainActor final class RectOpener: SheetOpener {
  let local: CGRect
  init(_ target: ExactSceneTarget, _ rect: CGRect) {
    local = rect
    super.init(target)
  }

  func visible(_ view: UIView, in window: UIView) -> CGRect? {
    guard [local.origin.x, local.origin.y, local.width, local.height].allSatisfy(\.isFinite),
      local.size.width > 0, local.size.height > 0
    else { return nil }
    let rect = local.offsetBy(dx: view.bounds.minX, dy: view.bounds.minY)
    return DialogHost.visibleRect(rect.intersection(view.bounds), of: view, in: window)?.0
  }
}

@MainActor func rectOpener(_ target: ExactSceneTarget, _ rect: DialogHost.DialogRect) -> SheetOpener
{
  RectOpener(target, rect.box)
}

@MainActor func hasSourceRect(_ controller: UIViewController) -> Bool {
  (controller as? AnchoredPanel)?.opener is RectOpener
}

/// The window stays still while a resize clips the word completely.
@MainActor func pointAtRect(
  _ controller: UIViewController?, _ opener: SheetOpener?, in host: SessionView
) -> Bool {
  guard let opener = opener as? RectOpener else { return true }
  guard host.snapshot?.inert(opener.mount.node) == false else { return false }
  guard let panel = controller as? AnchoredPanel, let popover = panel.popoverPresentationController,
    let view = opener.view(in: host), let window = view.window,
    let shown = opener.visible(view, in: window)
  else {
    NSLog(
      "Exact refused sourceRect. Give a finite rectangle with positive size visible in the source.")
    return false
  }
  panel.opener = opener
  popover.sourceItem = nil
  popover.sourceView = nil
  popover.sourceRect = shown
  popover.sourceView = window
  placePopover(popover, view, window)
  return true
}

@MainActor func followSourceRect(_ panel: AnchoredPanel, _ dialogs: DialogHost) -> Bool {
  guard let opener = panel.opener as? RectOpener, let host = dialogs.host else { return false }
  if opener.view(in: host) == nil {
    DispatchQueue.main.async { [weak dialogs, weak panel] in
      guard let panel, panel.opener === opener, opener.view(in: host) == nil else { return }
      dialogs?.close(UInt32(panel.view.tag))
    }
  }
  return true
}

@MainActor func attachSourceRect(
  _ popover: UIPopoverPresentationController, _ view: UIView, _ window: UIView
) -> Bool {
  guard let panel = popover.presentedViewController as? AnchoredPanel,
    let opener = panel.opener as? RectOpener
  else { return false }
  if let shown = opener.visible(view, in: window), shown != popover.sourceRect {
    popover.sourceRect = shown
  }
  return true
}
