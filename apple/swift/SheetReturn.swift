import UIKit

@MainActor func makeSheetReturns(_: DialogHost.Type) -> ListSheetReturns { ListSheetReturns() }

@MainActor func settleSheetReturn(_ host: SessionView, _ accepted: Bool) {
  let returns = host.dialogues.sheetReturns
  if accepted { returns.resume(host.dialogues) } else { returns.cancel() }
}

@MainActor final class ListSheetReturns: NSObject {
  final class Opener {
    let mount: (UInt32, UInt32)
    let anchor: UnsafeMutableRawPointer?
    let session: UInt64
    let generation: UInt32

    @MainActor init(_ host: SessionView?, _ node: UInt32, _ generation: UInt32) {
      mount = (node, generation)
      session = host?.snapshot?.header.session ?? 0
      self.generation = host?.snapshot?.header.generation ?? 0
      if let raw = host?.session, var target = host?.snapshot?.nativeTarget(node)?.target,
        target.generation == generation
      {
        anchor = exact_clock_shown_list_anchor(raw, &target)
      } else {
        anchor = nil
      }
    }

    deinit {
      if let anchor { exact_clock_shown_release_anchor(anchor) }
    }
  }

  private var pending: Opener?
  private var requestedWindow = false

  func capture(_ host: SessionView?, _ node: UInt32, _ generation: UInt32) -> Opener {
    Opener(host, node, generation)
  }

  @objc private func focusMoved(_: Notification) { cancel() }

  func cancel() {
    guard pending != nil else { return }
    NotificationCenter.default.removeObserver(self)
    pending = nil
  }

  func restore(_ dialogs: DialogHost, _ opener: Opener?) {
    guard let opener, opener.anchor != nil else {
      return MountedSheetReturns().restore(dialogs, opener?.mount)
    }
    cancel()
    pending = opener
    requestedWindow = false
    NotificationCenter.default.addObserver(
      self, selector: #selector(focusMoved(_:)), name: UIAccessibility.elementFocusedNotification,
      object: nil)
    resume(dialogs)
  }

  func resume(_ dialogs: DialogHost) {
    guard let opener = pending, let anchor = opener.anchor else { return }
    guard let host = dialogs.host, let raw = host.session, let scene = host.snapshot,
      scene.header.session == opener.session, scene.header.generation == opener.generation
    else { return cancel() }
    guard host.acknowledgement == nil else { return }
    var target = ExactSceneTarget(revision: 0, node: 0, generation: 0)
    var top = Double.nan
    guard exact_clock_shown_resolve_anchor(raw, anchor, &target, &top),
      scene.header.revision == target.revision,
      scene.node(target.node)?.generation == target.generation, !scene.inert(target.node),
      let view = host.views[target.node], view.window != nil, !view.isHidden
    else { return cancel() }
    if top.isFinite {
      // A jump posts the list's normal viewport report. Only its acknowledged
      // revision can supply the new mount. A refused or empty fill ends the wait.
      guard !requestedWindow, let scroll = view as? UIScrollView else { return cancel() }
      requestedWindow = true
      scroll.scrollRectToVisible(CGRect(x: 0, y: top, width: 1, height: 1), animated: false)
      host.flushReports(finishedOnly: true)
      if host.acknowledgement == nil { cancel() }
      return
    }
    cancel()
    dialogs.returnFocus(view)
  }
}
