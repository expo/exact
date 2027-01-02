import TipKit

import struct SwiftUI.Image
import struct SwiftUI.Text

@MainActor func syncTips(_ host: SessionView, _ scene: Snapshot) {
  guard #available(iOS 17, macOS 14, *) else { return }
  TipPresenter.attached(to: host).update(scene)
}

@available(iOS 17, macOS 14, *)
private struct AnchorLesson: Tip, Equatable {
  let id: String
  let heading: String
  let detail: String
  let symbol: String
  var title: Text { Text(verbatim: heading) }
  var message: Text? { detail.isEmpty ? nil : Text(verbatim: detail) }
  var image: Image? { symbol.isEmpty ? nil : Image(systemName: symbol) }
}

@available(iOS 17, macOS 14, *)
@MainActor private final class TipPresenter {
  private static let token = NSObject()
  private weak var host: SessionView?
  private var offers: [UInt32: AnchorLesson] = [:]
  private var watchers: [UInt32: Task<Void, Never>] = [:]
  private var showing: UInt32?
  #if os(macOS)
    private var panel: TipNSPopover?
  #else
    private var panel: TipUIPopoverViewController?
  #endif

  static func attached(to host: SessionView) -> TipPresenter {
    let key = UnsafeRawPointer(Unmanaged.passUnretained(token).toOpaque())
    if let current = objc_getAssociatedObject(host, key) as? TipPresenter { return current }
    let presenter = TipPresenter()
    presenter.host = host
    objc_setAssociatedObject(host, key, presenter, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    do {
      try Tips.configure()
    } catch {
      NSLog("Tips.configure() failed: %@", String(describing: error))
    }
    return presenter
  }

  deinit {
    for task in watchers.values { task.cancel() }
  }

  func update(_ scene: Snapshot) {
    var rows: [UInt32: String] = [:]
    withUnsafeMutablePointer(to: &rows) { pointer in
      exact_snapshot_visit_tips(scene.raw, pointer) { context, node, bytes, count in
        context!.assumingMemoryBound(to: [UInt32: String].self).pointee[node] =
          String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
      }
    }
    var next: [UInt32: AnchorLesson] = [:]
    for (node, row) in rows {
      let parts = row.components(separatedBy: "\0")
      guard parts.count == 5, !parts[1].isEmpty else { continue }
      let tip = AnchorLesson(id: parts[1], heading: parts[2], detail: parts[3], symbol: parts[4])
      if parts[0] == "1" {
        if tip.shouldDisplay || tip.status == .pending { tip.invalidate(reason: .actionPerformed) }
      } else if !tip.heading.isEmpty {
        next[node] = tip
      }
    }
    for (node, tip) in offers where next[node] != tip {
      watchers.removeValue(forKey: node)?.cancel()
      if showing == node { dismiss() }
    }
    for (node, tip) in next where offers[node] != tip {
      watchers[node] = Task { [weak self] in
        for await status in tip.statusUpdates {
          guard !Task.isCancelled, let self else { return }
          if showing == node && !tip.shouldDisplay { dismiss() }
          present()
          if case .invalidated = status { return }
        }
      }
    }
    offers = next
    present()
  }

  private func dismiss() {
    #if os(macOS)
      panel?.close()
    #else
      panel?.dismiss(animated: false)
    #endif
    panel = nil
    showing = nil
  }

  private func present() {
    guard showing == nil, let host, let window = host.window else { return }
    for node in offers.keys.sorted() {
      guard let tip = offers[node], tip.shouldDisplay else { continue }
      #if os(macOS)
        guard
          let view = macToolbarAnchor(window.toolbar, node, requireEnabled: false)?.view
            ?? host.views[node], view.window === window, !view.visibleRect.isEmpty
        else { continue }
        let popover = TipNSPopover(tip)
        popover.show(relativeTo: view.bounds, of: view, preferredEdge: .maxY)
      #else
        var controller: UIViewController?
        var source: (any UIPopoverPresentationControllerSourceItem)?
        #if NAV_CHROME
          if let (owner, item) = host.sharingBarItem(node, in: window) {
            controller = owner
            source = item
          }
        #endif
        if source == nil, let view = host.views[node], view.window === window,
          !view.isHidden, !view.bounds.isEmpty
        {
          source = view
          var current: UIResponder? = view
          while let responder = current {
            if let owner = responder as? UIViewController {
              controller = owner
              break
            }
            current = responder.next
          }
        }
        guard let source, let controller, controller.presentedViewController == nil else {
          continue
        }
        let popover = TipUIPopoverViewController(tip, sourceItem: source)
        controller.present(popover, animated: true)
      #endif
      panel = popover
      showing = node
      return
    }
  }
}
