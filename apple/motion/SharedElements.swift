import ObjectiveC
import UIKit

/// Pairs on adjacent pages of one stack (LLP 1013.000). The upper view travels with UIKit's
/// transition so that a Back swipe can hold it in place or reverse it.
@MainActor private final class SharedElements {
  static let key = unsafeBitCast(SharedElements.self, to: UnsafeRawPointer.self)
  /// The element beneath, by the one above.
  var sources: [UInt32: UInt32] = [:]
  /// The pairs of a page that this revision closes, whose nodes are gone.
  struct Pair {
    weak var element: UIView?
    weak var paint: CALayer?
    let source: UInt32
  }
  var closing: [Pair] = []
  /// A node that only paints or groups needs a view to fly. Keep that view until the node goes
  /// away, even when the page above closes and the pair disappears.
  var raised: Set<UInt32> = []
  var pending: [() -> Void] = []

  static func of(_ host: SessionView) -> SharedElements {
    if let held = objc_getAssociatedObject(host, key) as? SharedElements { return held }
    let made = SharedElements()
    objc_setAssociatedObject(host, key, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return made
  }
}

/// Note the pairs of a revision before it removes a view.
@MainActor func raisedNodes(_ host: SessionView, _ revision: SceneRevision, _ ids: [UInt32])
  -> [UInt32]
{
  let shared = SharedElements.of(host)
  shared.closing.removeAll()
  if host.snapshot?.header.whole != 0 {
    shared.sources.removeAll()
    shared.raised.removeAll()
  }
  // Removing a node also removes its source without a separate table removal.
  for row in revision.removals {
    let node = UInt32(truncatingIfNeeded: row.key)
    if row.table == SceneTable.node.rawValue {
      shared.raised.remove(node)
    } else if row.table != SceneTable.routesource.rawValue {
      continue
    }
    if let source = shared.sources.removeValue(forKey: node), let view = host.views[node],
      host.keepsDepartingAttachment(view.layer)
    {
      shared.closing.append(
        .init(element: view, paint: host.independentPaint(node), source: source))
    }
  }
  for row in revision.route_sources where host.entryByNode[row.node] == nil {
    shared.sources[row.node] = row.source
    shared.raised.formUnion([row.node, row.source])
  }
  return ids + revision.route_sources.flatMap { [$0.node, $0.source] }
}

@MainActor func sharesElement(_ host: SessionView, _ node: ExactSceneNode) -> Bool {
  SharedElements.of(host).raised.contains(node.node)
}

/// A push starts during layout, before the revision mounts the new page's elements. A pop can
/// start in finishPendingPops, after the revision has removed them from the view index.
@MainActor func flyAppliedElements(_ host: SessionView) {
  let shared = SharedElements.of(host)
  for start in shared.pending { start() }
  shared.pending.removeAll()
}

@MainActor func flySharedElements(_ host: SessionView, _ nav: UINavigationController) {
  guard let change = nav.transitionCoordinator, change.isAnimated,
    !UIAccessibility.isReduceMotionEnabled, let from = change.viewController(forKey: .from),
    let to = change.viewController(forKey: .to), nav.topViewController === to
  else { return }
  let opens = nav.viewControllers.contains(from)
  let (above, beneath) = opens ? (to, from) : (from, to)
  if #available(iOS 18.0, *), above.preferredTransition != nil { return }
  let shared = SharedElements.of(host)
  let closing = shared.closing
  guard !shared.sources.isEmpty || !closing.isEmpty else { return }

  let progress = PageProgress()
  let start = { [weak host] in
    guard let host else { return }
    let pairs = SharedElements.of(host).sources.map { node, source in
      SharedElements.Pair(
        element: host.views[node], paint: host.independentPaint(node), source: source)
    }
    let flights = (pairs + closing).compactMap { pair -> Flight? in
      guard let element = pair.element, let source = host.views[pair.source] else { return nil }
      return Flight(
        element, paint: pair.paint, from: source, background: host.independentPaint(pair.source),
        above: above, beneath: beneath, opens: opens, change)
    }
    progress.start(flights)
  }
  progress.alpha = 0
  change.containerView.addSubview(progress)
  if !change.animate(
    alongsideTransition: { _ in
      progress.alpha = 1
      if host.installing { shared.pending.append(start) } else { start() }
    }, completion: { _ in progress.finish() })
  {
    progress.finish()
  }
}

/// UIKit animates the probe even when the new element isn't mounted yet. Its presentation
/// opacity follows the finger, including a pause or a reversal, on the same clock as the page.
@MainActor private final class PageProgress: UIView {
  private var flights: [Flight] = []
  private var link: CADisplayLink?
  private var last: Float = 0

  func start(_ flights: [Flight]) {
    guard !flights.isEmpty, superview != nil else { return }
    self.flights = flights
    UIView.performWithoutAnimation { for flight in flights { flight.start() } }
    let link = CADisplayLink(target: self, selector: #selector(step))
    link.add(to: .main, forMode: .common)
    self.link = link
  }

  @objc private func step() {
    guard let value = layer.presentation()?.opacity, value != last else { return }
    last = value
    for flight in flights { flight.fly(CGFloat(value)) }
  }

  func finish() {
    link?.invalidate()
    link = nil
    for flight in flights { flight.land() }
    flights.removeAll()
    removeFromSuperview()
  }
}

// An app without images has no view that waits for pixels.
private func lendPixels<T: UIView>(_: T, from _: UIView) {}

/// The moving view uses its original parent's coordinates so it can still receive layout updates.
@MainActor private final class Flight: UIView {
  private let element: UIView
  private let source: UIView
  private let paint: CALayer?
  private let background: CALayer?
  private let backgroundMask: CALayer?
  private let hiddenPaint = CALayer()
  private weak var parent: UIView?
  private weak var following: CALayer?
  private let index: Int
  private let pages: (above: UIView, beneath: UIView)
  private let opens: Bool
  private let container: UIView
  /// What the source shows, for an element that looks different.
  private let picture = UIImageView()
  private let hole = CALayer()
  private let sourceMask: CALayer?
  private var posed = CGRect.null
  private let home: (frame: CGRect, radius: CGFloat, clips: Bool)

  init?(
    _ element: UIView, paint: CALayer?, from source: UIView, background: CALayer?,
    above: UIViewController, beneath: UIViewController,
    opens: Bool, _ change: UIViewControllerTransitionCoordinator
  ) {
    guard let parent = element.superview, let page = above.viewIfLoaded,
      let under = beneath.viewIfLoaded, element.isDescendant(of: page),
      source.isDescendant(of: under), element.transform.isIdentity, element.frame.width > 0,
      Self.shows(element, in: page), Self.shows(source, in: under), !Self.keepsPlace(element)
    else { return nil }
    self.paint = paint
    self.background = background
    backgroundMask = background?.mask
    let layers = parent.layer.sublayers ?? []
    (self.element, self.source, self.parent, self.opens) = (element, source, parent, opens)
    index = parent.subviews.firstIndex(of: element) ?? 0
    following = layers.firstIndex(of: element.layer).flatMap {
      layers.indices.contains($0 + 1) ? layers[$0 + 1] : nil
    }
    pages = (page, under)
    container = change.containerView
    home = (element.frame, element.layer.cornerRadius, element.clipsToBounds)
    sourceMask = source.layer.mask
    super.init(frame: .zero)
    isUserInteractionEnabled = false
    accessibilityElementsHidden = true
  }
  required init?(coder: NSCoder) { fatalError() }

  /// Whether a part of the view is in the page and in every box around it that clips.
  private static func shows(_ view: UIView, in page: UIView) -> Bool {
    var (box, seen) = (view, view.bounds)
    while box !== page, let outer = box.superview {
      if box.isHidden || box.alpha == 0 { return false }
      seen = box.convert(seen, to: outer)
      if outer.clipsToBounds || outer === page { seen = seen.intersection(outer.bounds) }
      if seen.width < 1 || seen.height < 1 { return false }
      box = outer
    }
    return true
  }

  /// An editor would lose its focus, and a view with a controller its place among the others.
  private static func keepsPlace(_ view: UIView) -> Bool {
    view is UITextInput || view.next is UIViewController
      || view.subviews.contains(where: keepsPlace)
  }

  private func pose(_ rect: CGRect, radius: CGFloat) {
    let scale = max(rect.width / home.frame.width, 0.001)
    transform = CGAffineTransform(scaleX: scale, y: scale)
    let size = CGSize(width: home.frame.width, height: rect.height / scale)
    bounds = CGRect(origin: home.frame.origin, size: size)
    center = CGPoint(x: rect.midX, y: rect.midY)
    if paint?.superlayer === layer { paint?.frame = bounds }
    for view in [element, picture] {
      view.frame = bounds
      view.layer.cornerRadius = radius / scale
    }
    posed = element.frame
  }

  /// At rest each page fills the transition container. Convert within each page so UIKit's
  /// slide does not move the element a second time.
  func fly(_ progress: CGFloat) {
    guard let parent, element.superview === self else { return }
    let upper = parent.convert(home.frame, to: pages.above)
    let lower = source.convert(source.bounds, to: pages.beneath)
    let t = opens ? progress : 1 - progress
    func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + t * (b - a) }
    pose(
      CGRect(
        x: mix(lower.minX, upper.minX), y: mix(lower.minY, upper.minY),
        width: mix(lower.width, upper.width), height: mix(lower.height, upper.height)),
      radius: mix(source.layer.cornerRadius, home.radius))
    picture.alpha = 1 - t
  }

  func start() {
    lendPixels(element, from: source)
    let format = UIGraphicsImageRendererFormat(for: source.traitCollection)
    picture.image = UIGraphicsImageRenderer(bounds: source.bounds, format: format).image {
      background?.render(in: $0.cgContext)
      source.layer.render(in: $0.cgContext)
    }
    picture.contentMode = .scaleAspectFill
    picture.clipsToBounds = true
    source.layer.mask = hole
    background?.mask = hiddenPaint
    container.addSubview(self)
    if let paint { layer.addSublayer(paint) }
    addSubview(element)
    addSubview(picture)
    element.clipsToBounds = home.clips || home.radius > 0 || source.layer.cornerRadius > 0
    fly(0)
  }

  /// Return the element to its place among the views and the bare layers of its parent.
  func land() {
    if element.superview === self, let parent {
      parent.insertSubview(element, at: min(index, parent.subviews.count))
      if let following, following.superlayer === parent.layer {
        parent.layer.insertSublayer(element.layer, below: following)
      }
    }
    if let paint, paint.superlayer === layer, let owner = element.layer.superlayer {
      paint.frame = element.frame
      owner.insertSublayer(paint, below: element.layer)
    }
    if background?.mask === hiddenPaint { background?.mask = backgroundMask }
    if source.layer.mask === hole { source.layer.mask = sourceMask }
    removeFromSuperview()
  }

  /// The element lands, or a revision mounts it elsewhere on the way.
  override func willRemoveSubview(_ subview: UIView) {
    super.willRemoveSubview(subview)
    guard subview === element else { return }
    UIView.performWithoutAnimation {
      if element.frame == posed { element.frame = home.frame }
      element.layer.cornerRadius = home.radius
      element.clipsToBounds = home.clips
    }
    picture.isHidden = true
  }
}
