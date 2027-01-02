import TipKit

import struct SwiftUI.Image
import struct SwiftUI.Text

@MainActor func closeTips(_ host: SessionView) {
  guard #available(iOS 17, macOS 14, *) else { return }
  TipPresenter.detach(from: host)
}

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
@MainActor private final class TipPresenter: NSObject {
  private static let token = NSObject()
  private weak var host: SessionView?
  private var offers: [UInt32: AnchorLesson] = [:]
  private var watchers: [UInt32: Task<Void, Never>] = [:]
  private var rows: [UInt32: String] = [:]
  private var closedOffers: Set<UInt32> = []
  private var showing: UInt32?
  #if os(macOS)
    private var panel: TipNSPopover? {
      willSet {
        if let panel {
          NotificationCenter.default.removeObserver(
            self, name: NSPopover.didCloseNotification, object: panel)
        }
      }
    }
  #else
    private var panel: TipUIPopoverViewController?
  #endif

  private var watched: [ObjectIdentifier] = []
  private var attachment: TipAttachment?
  #if os(macOS)
    @objc private func moved(_ notification: Notification) {
      Task { @MainActor in present() }
    }
  #else
    private var geometry: [NSKeyValueObservation] = []
  #endif

  private func awaitWindow(_ host: SessionView) {
    guard attachment == nil else { return }
    let probe = TipAttachment()
    attachment = probe
    probe.ready = { [weak self] in
      Task { @MainActor in self?.present() }
    }
    host.addSubview(probe)
  }

  #if os(macOS)
    @objc private func closed(_ notification: Notification) {
      guard notification.object as? TipNSPopover === panel else { return }
      userDismissed()
    }
  #endif

  private func userDismissed() {
    guard let node = showing else { return }
    panel = nil
    showing = nil
    // A transient close ends this presentation. TipKit records explicit dismissal.
    closedOffers.insert(node)
    watchers.removeValue(forKey: node)?.cancel()
    present()
  }

  private static func key() -> UnsafeRawPointer {
    UnsafeRawPointer(Unmanaged.passUnretained(token).toOpaque())
  }

  static func detach(from host: SessionView) {
    guard let presenter = objc_getAssociatedObject(host, key()) as? TipPresenter else { return }
    presenter.host = nil
    presenter.stopWatchingGeometry()
    presenter.attachment?.removeFromSuperview()
    for task in presenter.watchers.values { task.cancel() }
    presenter.watchers.removeAll()
    presenter.dismiss()
    objc_setAssociatedObject(host, key(), nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  static func attached(to host: SessionView) -> TipPresenter {
    if let current = objc_getAssociatedObject(host, key()) as? TipPresenter { return current }
    let presenter = TipPresenter()
    presenter.host = host
    objc_setAssociatedObject(host, key(), presenter, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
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
    var input = (previous: rows, current: [UInt32: String]())
    withUnsafeMutablePointer(to: &input) { pointer in
      exact_snapshot_visit_tips(scene.raw, pointer) { context, node, bytes, count in
        let cache = context!.assumingMemoryBound(
          to: (previous: [UInt32: String], current: [UInt32: String]).self)
        let data = UnsafeBufferPointer(start: bytes, count: count)
        if let old = cache.pointee.previous[node], old.utf8.elementsEqual(data) {
          cache.pointee.current[node] = old
        } else {
          cache.pointee.current[node] = String(decoding: data, as: UTF8.self)
        }
      }
    }
    if rows == input.current {
      if !offers.isEmpty { present() }
      return
    }
    rows = input.current
    var next: [UInt32: AnchorLesson] = [:]
    for (node, row) in rows {
      var bytes = row.utf8.dropFirst()
      func field() -> String? {
        guard let colon = bytes.firstIndex(of: UInt8(ascii: ":")),
          let length = Int(String(decoding: bytes[..<colon], as: UTF8.self)), length >= 0
        else { return nil }
        bytes = bytes[bytes.index(after: colon)...]
        guard let end = bytes.index(bytes.startIndex, offsetBy: length, limitedBy: bytes.endIndex)
        else { return nil }
        defer { bytes = bytes[end...] }
        return String(decoding: bytes[..<end], as: UTF8.self)
      }
      guard let id = field(), !id.isEmpty, let heading = field(), let detail = field()
      else { continue }
      let tip = AnchorLesson(
        id: id, heading: heading, detail: detail, symbol: String(decoding: bytes, as: UTF8.self))
      if row.utf8.first == UInt8(ascii: "1") {
        if tip.shouldDisplay || tip.status == .pending { tip.invalidate(reason: .actionPerformed) }
      } else if !tip.heading.isEmpty {
        next[node] = tip
      }
    }
    for (node, tip) in offers where next[node] != tip {
      watchers.removeValue(forKey: node)?.cancel()
      closedOffers.remove(node)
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
    let previous = panel
    panel = nil
    showing = nil
    #if os(macOS)
      previous?.close()
    #else
      previous?.dismiss(animated: false) { [weak self] in self?.present() }
    #endif
  }

  private func watch(_ views: [TipView]) {
    let identities = views.map(ObjectIdentifier.init)
    guard identities != watched else { return }
    stopWatchingGeometry()
    watched = identities
    for view in views {
      #if os(macOS)
        for name in [NSView.frameDidChangeNotification, NSView.boundsDidChangeNotification] {
          NotificationCenter.default.addObserver(
            self, selector: #selector(moved), name: name, object: view)
        }
      #else
        for key in [\UIView.bounds, \UIView.frame] {
          geometry.append(
            view.observe(key) { [weak self] _, _ in
              Task { @MainActor in self?.present() }
            })
        }
      #endif
    }
  }

  private func stopWatchingGeometry() {
    watched.removeAll()
    #if os(macOS)
      for name in [NSView.frameDidChangeNotification, NSView.boundsDidChangeNotification] {
        NotificationCenter.default.removeObserver(self, name: name, object: nil)
      }
    #else
      geometry.removeAll()
    #endif
  }

  private func present() {
    #if !os(macOS)
      if let panel, panel.presentingViewController == nil {
        userDismissed()
        return
      }
    #endif
    guard showing == nil, let host else { return }
    var geometryViews: [TipView] = []
    defer { watch(geometryViews) }
    func waitForGeometry(_ anchor: TipView) {
      var current: TipView? = anchor
      while let view = current {
        geometryViews.append(view)
        current = view.superview
      }
    }
    if host.window == nil && !offers.isEmpty {
      awaitWindow(host)
      return
    }
    attachment?.removeFromSuperview()
    attachment = nil
    guard let window = host.window else { return }
    for node in offers.keys.sorted() where !closedOffers.contains(node) {
      guard let tip = offers[node], tip.shouldDisplay else { continue }
      #if os(macOS)
        guard
          let view = macToolbarAnchor(window.toolbar, node, requireEnabled: false)?.view
            ?? host.views[node], view.window === window
        else { continue }
        if view.bounds.isEmpty || view.visibleRect.isEmpty {
          waitForGeometry(view)
          continue
        }
        let popover = TipNSPopover(tip)
        NotificationCenter.default.addObserver(
          self, selector: #selector(closed), name: NSPopover.didCloseNotification, object: popover)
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
          !view.isHidden
        {
          guard !view.bounds.isEmpty,
            window.bounds.intersects(view.convert(view.bounds, to: window))
          else {
            waitForGeometry(view)
            continue
          }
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
        popover.popoverPresentationController?.delegate = self
        let probe = TipAttachment()
        probe.removed = { [weak self, weak popover] in
          Task { @MainActor in
            guard let self, let popover, self.panel === popover else { return }
            self.present()
          }
        }
        popover.view.addSubview(probe)
        controller.present(popover, animated: true)
      #endif
      geometryViews.removeAll()
      panel = popover
      showing = node
      return
    }
  }
}

#if os(macOS)
  private typealias TipView = NSView
#else
  private typealias TipView = UIView

  @available(iOS 17, *)
  extension TipPresenter: UIPopoverPresentationControllerDelegate {
    func presentationControllerDidDismiss(_ controller: UIPresentationController) {
      if controller.presentedViewController === panel { userDismissed() }
    }
  }
#endif

@MainActor private final class TipAttachment: TipView {
  var ready: (() -> Void)?
  #if os(macOS)
    override func viewDidMoveToWindow() {
      super.viewDidMoveToWindow()
      if window != nil { ready?() }
    }
  #else
    var removed: (() -> Void)?
    override func didMoveToWindow() {
      super.didMoveToWindow()
      if window == nil { removed?() }
      if window != nil { ready?() }
    }
  #endif
}
