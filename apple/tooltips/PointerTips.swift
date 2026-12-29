import UIKit

// A title and a spoken description share the Mac's advisory row. The other
// accessibility fields, when present, follow both.
func spokenHint(_ advice: Substring) -> String? {
  guard let end = advice.firstIndex(of: "\0") else { return nil }
  return String(advice[advice.index(after: end)...])
}

// Borrow the row only for the lookup. Mounting and hit testing need just the first byte.
private func titleBytes(_ scene: Snapshot, _ id: UInt32) -> UnsafeBufferPointer<UInt8> {
  var count = 0
  let bytes = exact_snapshot_side_text(
    scene.raw, SceneTable.advisorytitle.rawValue, UInt64(id), &count)
  return UnsafeBufferPointer(start: bytes, count: count)
}

@MainActor func needsTitleView(_ scene: Snapshot, _ id: UInt32) -> Bool {
  UIDevice.current.userInterfaceIdiom == .pad && (titleBytes(scene, id).first ?? 0) > 1
}

// A title can give a box its own view without changing the node or its frame.
@MainActor func withTitleChanges(_ ids: [UInt32], _ revision: Revision) -> [UInt32] {
  guard revision.tableMask & SceneTable.advisoryTitleBit != 0, revision.header.whole == 0,
    UIDevice.current.userInterfaceIdiom == .pad
  else { return ids }
  var changed = ids
  changed.append(contentsOf: revision.advisory_titles.lazy.map(\.node))
  for row in revision.removals where row.table == SceneTable.advisorytitle.rawValue {
    changed.append(UInt32(truncatingIfNeeded: row.key))
  }
  return changed
}

// A probe can find a passive label or box without making it a touch target.
private final class TitleProbe: UIEvent {
  let host: SessionView
  override var type: UIEvent.EventType { .hover }
  init(_ host: SessionView) { self.host = host }
}

func isTitleProbe(_ event: UIEvent?) -> Bool { event is TitleProbe }

@MainActor private func titleNode(_ host: SessionView, _ scene: Snapshot, _ view: UIView) -> UInt32?
{
  guard let id = UInt32(exactly: view.tag), host.views[id] === view,
    let node = scene.node(id), node.flags & SceneFlag.disabled == 0,
    !scene.inert(id), cssCanReceive(view)
  else { return nil }
  return id
}

@MainActor func titleHit(_ view: UIView, _ point: CGPoint, _ event: UIEvent?) -> Bool {
  guard let host = (event as? TitleProbe)?.host, let scene = host.snapshot,
    !view.isHidden, view.alpha > 0.01, view.bounds.contains(point),
    let id = titleNode(host, scene, view)
  else { return false }
  return needsTitleView(scene, id)
}

@MainActor private let tipsKey = unsafeBitCast(PointerTips.self, to: UnsafeRawPointer.self)

@MainActor private func tips(_ host: SessionView) -> PointerTips? {
  objc_getAssociatedObject(host, tipsKey) as? PointerTips
}

@MainActor func installPointerTips(_ host: SessionView) {
  guard let window = host.window, host.traitCollection.userInterfaceIdiom == .pad else { return }
  if tips(host)?.hover.view === window { return }
  closePointerTips(host)
  let reader = PointerTips(host, window)
  objc_setAssociatedObject(host, tipsKey, reader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func closePointerTips(_ host: SessionView) {
  tips(host)?.close()
  objc_setAssociatedObject(host, tipsKey, nil, .OBJC_ASSOCIATION_ASSIGN)
}

@MainActor func refreshPointerTips(_ host: SessionView) {
  tips(host)?.refresh()
}

@MainActor final class PointerTips: NSObject, UIGestureRecognizerDelegate {
  private static let dwell: TimeInterval = 0.65
  private weak var host: SessionView?
  let hover = UIHoverGestureRecognizer()
  private let interrupt = UIPanGestureRecognizer()
  private var delay: Timer?
  private weak var anchor: UIView?
  private var point = CGPoint.zero
  private var bubble: UIView?
  private(set) var observations: [NSKeyValueObservation] = []

  init(_ host: SessionView, _ window: UIWindow) {
    self.host = host
    super.init()
    hover.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)]
    hover.addTarget(self, action: #selector(moved))
    interrupt.allowedScrollTypesMask = .all
    for input in [hover, interrupt] {
      input.delegate = self
      input.cancelsTouchesInView = false
      input.delaysTouchesEnded = false
      window.addGestureRecognizer(input)
    }
    NotificationCenter.default.addObserver(
      self, selector: #selector(dismiss), name: UIScene.willDeactivateNotification,
      object: window.windowScene)
  }

  func close() {
    NotificationCenter.default.removeObserver(self)
    dismiss()
    for input in [hover, interrupt] { input.view?.removeGestureRecognizer(input) }
  }

  deinit { NotificationCenter.default.removeObserver(self) }

  // Observe the start of a press or wheel scroll without entering the gesture contest.
  func gestureRecognizer(_ input: UIGestureRecognizer, shouldReceive event: UIEvent) -> Bool {
    if input === hover { return true }
    if event.type == .touches || event.type == .scroll { dismiss() }
    return false
  }

  func gestureRecognizer(
    _: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith _: UIGestureRecognizer
  ) -> Bool { true }

  @objc private func moved() {
    move(hover.state, to: hover.location(in: hover.view))
  }

  func move(_ state: UIGestureRecognizer.State, to next: CGPoint) {
    guard state == .began || state == .changed else { return dismiss() }
    let stationary = point == next
    point = next
    guard let (text, view) = target(at: point) else { return dismiss() }
    if anchor === view {
      if !stationary { delay?.fireDate = Date(timeIntervalSinceNow: Self.dwell) }
      return
    }
    let showing = bubble != nil
    dismiss()
    anchor = view
    for case let scroll as UIScrollView in sequence(first: view, next: \.superview) {
      observations.append(
        scroll.observe(\.contentOffset, options: [.old, .new]) { [weak self] _, change in
          if change.oldValue != change.newValue { MainActor.assumeIsolated { self?.dismiss() } }
        })
    }
    if showing {
      show(text)
    } else {
      delay = Timer.scheduledTimer(
        timeInterval: Self.dwell, target: self, selector: #selector(reveal), userInfo: nil,
        repeats: false
      )
    }
  }

  @objc private func dismiss() {
    anchor = nil
    delay?.invalidate()
    delay = nil
    observations.removeAll()
    bubble?.removeFromSuperview()
    bubble = nil
  }

  func target(at point: CGPoint) -> (String, UIView)? {
    guard let host, let scene = host.snapshot, let window = hover.view,
      let hit = window.hitTest(point, with: TitleProbe(host))
    else { return nil }
    for view in sequence(first: hit, next: \.superview) {
      guard let id = titleNode(host, scene, view) else { continue }
      let bytes = titleBytes(scene, id).prefix { $0 > 1 }
      if !bytes.isEmpty { return (String(decoding: bytes, as: UTF8.self), view) }
    }
    return nil
  }

  func refresh() {
    if bubble != nil { reveal() }
  }

  @objc private func reveal() {
    delay = nil
    guard let (text, view) = target(at: point), anchor === view else { return dismiss() }
    show(text)
  }

  private func show(_ text: String) {
    guard let window = hover.view else { return dismiss() }
    if let label = bubble?.subviews.first as? UILabel, label.text == text { return }
    bubble?.removeFromSuperview()
    let area = window.safeAreaLayoutGuide.layoutFrame.insetBy(dx: 6, dy: 6)
    guard area.width > 20, area.height > 12 else { return dismiss() }
    let label = UILabel()
    label.text = text
    label.textColor = .label
    label.font = .preferredFont(forTextStyle: .footnote)
    label.numberOfLines = 0
    label.isAccessibilityElement = false
    let size = label.sizeThatFits(
      CGSize(width: min(320, area.width - 20), height: area.height - 12))
    let width = min(area.width, ceil(size.width) + 20)
    let height = min(area.height, ceil(size.height) + 12)
    let x = max(area.minX, min(point.x - 10, area.maxX - width))
    let below = point.y + 22
    let y = below + height <= area.maxY ? below : max(area.minY, point.y - height - 16)
    let tip = UIView(frame: CGRect(x: x, y: y, width: width, height: height))
    tip.isUserInteractionEnabled = false
    tip.accessibilityElementsHidden = true
    tip.backgroundColor = .secondarySystemBackground
    tip.layer.cornerRadius = 8
    tip.layer.shadowOpacity = 0.22
    tip.layer.shadowOffset = CGSize(width: 0, height: 2)
    tip.layer.shadowRadius = 5
    label.frame = tip.bounds.insetBy(dx: 10, dy: 6)
    tip.addSubview(label)
    window.addSubview(tip)
    bubble = tip
  }
}
