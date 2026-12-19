import UIKit

// Folding can turn the interface while switching to a different display.
func rotatesViewport(from old: CGSize, to size: CGSize, transform: CGAffineTransform) -> Bool {
  !transform.isIdentity && old.width == size.height && old.height == size.width
}

#if SCROLL && VIEWPORT
  private func sameLayoutLength(_ value: CGFloat, _ edge: CGFloat) -> Bool {
    (value * 64).rounded() == (edge * 64).rounded()
  }

  extension UIScrollView {
    fileprivate var canRestoreReader: Bool { !isTracking && !isDragging && !isDecelerating }
  }

  class ViewportScroll: ViewportScrollBase {
    fileprivate weak var insetOwner: SessionView?

    override func adjustedContentInsetDidChange() {
      super.adjustedContentInsetDidChange()
      if let host = insetOwner, let id = UInt32(exactly: tag), host.views[id] === self {
        refitScrollWidth(host, self, id, shrinkOnly: true)
      }
    }

    // During a fold a field can request its old width and scroll past the narrowed document.
    override func scrollRectToVisible(_ rect: CGRect, animated: Bool) {
      let width = contentSize.width
      let inset = adjustedContentInset
      var target = rect
      if !rect.isEmpty, width > 0, width + inset.left + inset.right <= bounds.width,
        rect.minX < 0 || rect.maxX > width
      {
        target.origin.x = 0
        target.size.width = width
      }
      super.scrollRectToVisible(target, animated: animated)
    }

    // The document keeps the safe width. Only the native window on it widens.
    fileprivate(set) var stripInsets = UIEdgeInsets.zero

    // A split can lose its side insets before narrowing. Follow UIKit’s temporary clamp
    // only while both the document and reader still match it.
    fileprivate var stripReader: (size: CGSize, x: CGFloat, end: Bool, expected: CGFloat)?

    fileprivate func rememberStripReader(_ position: ViewportScrollInsets.Position) {
      let x = max(0, position.offset.x + position.leading.x)
      stripReader = (contentSize, x, position.right, x)
    }

    // At an exact fit UIKit can pick either edge. Record it before a later swipe.
    override var frame: CGRect {
      get { super.frame }
      set {
        let leavingFit =
          stripReader?.expected == 0 && stripInsets == .zero
          && bounds.width == contentSize.width && newValue.width < bounds.width
        #if NAV_CHROME
          let previousTop = super.frame.minY
        #endif
        super.frame = newValue
        #if NAV_CHROME
          // Let the bar reclaim its large title when the list moves below it.
          if previousTop != newValue.minY, let host = insetOwner, let id = UInt32(exactly: tag),
            let route = host.scrollInsets.routes[id] ?? nil, let entry = host.entryByNode[route],
            let controller = host.controllers[entry.visit],
            let bar = controller.navigationController?.navigationBar,
            bar.prefersLargeTitles, controller.contentScrollView(for: .top) === self
          {
            bar.setNeedsLayout()
          }
        #endif
        if leavingFit && canRestoreStrip {
          stripReader?.expected = contentOffset.x + adjustedContentInset.left
        }
      }
    }

    fileprivate var canRestoreStrip: Bool {
      canRestoreReader && contentInsetAdjustmentBehavior == .automatic
    }

    fileprivate func stripPosition(
      _ sides: UIEdgeInsets, _ previous: inout ViewportScrollInsets.Position?
    ) {
      guard canRestoreStrip else {
        stripReader = nil
        return
      }
      if stripReader == nil, stripInsets != .zero && sides == .zero, let position = previous {
        rememberStripReader(position)
      } else if var saved = stripReader {
        let inset = adjustedContentInset
        let limit = max(0, contentSize.width + inset.left + inset.right - bounds.width)
        saved.expected = min(saved.expected, limit)
        // When all cards fit, the measured span can omit trailing padding.
        // Require the original extent once the cards scroll again.
        let fits =
          limit == 0 && saved.size.width <= bounds.width
          && contentSize.width < saved.size.width && contentSize.height == saved.size.height
        guard saved.size == contentSize || fits,
          abs(contentOffset.x + inset.left - saved.expected) <= 0.5
        else {
          stripReader = nil
          return
        }
        // As the sidebar returns in stages, a clamp can look like a trailing attachment.
        // Keep the reader until the old card is reachable away from the end.
        let nearEnd = !saved.end && saved.x >= limit - ViewportScrollInsets.Position.edgeTolerance
        if sides == .zero || limit < saved.x || nearEnd {
          let reachable = saved.end ? limit : min(saved.x, limit)
          // An inset exchange still needs the original edge choice.
          let moved = !sameLayoutLength(reachable, saved.expected)
          saved.expected = reachable
          stripReader = saved
          guard moved || previous != nil else { return }
        } else {
          stripReader = nil
        }
        var position = previous ?? .init(self)
        position.offset.x = saved.x - position.leading.x
        position.left = false
        position.right = saved.end
        previous = position
      }
    }

    func stripFrame(_ rect: CGRect) -> CGRect {
      if stripInsets == .zero, stripReader == nil {
        // A compact gallery can lose all travel without gaining side insets on rotation.
        guard rect.width != bounds.width, contentSize.height <= bounds.height else { return rect }
        let fitting =
          rect.width < bounds.width && contentSize.width == bounds.width && contentOffset.x == 0
        let scrolled = contentSize.width > bounds.width && contentOffset.x > 0
        guard fitting || scrolled, let owner = insetOwner, usesScrollPadding(owner),
          owner.scrollInsets.routes.count > 1,
          adjustedContentInset.left == 0, adjustedContentInset.right == 0
        else { return rect }
      }
      let next = extendedFrame(rect)
      guard next.width != bounds.width else { return next }
      // Read before widening clamps a swipe or narrowing moves the last card off the edge.
      if !canRestoreStrip {
        stripReader = nil
        return next
      }
      if let saved = stripReader {
        guard saved.size == contentSize,
          abs(contentOffset.x + adjustedContentInset.left - saved.expected) > 0.5
        else { return next }
      }
      rememberStripReader(.init(self))
      return next
    }

    private func extendedFrame(_ rect: CGRect) -> CGRect {
      CGRect(
        x: rect.minX - stripInsets.left, y: rect.minY,
        width: rect.width + stripInsets.left + stripInsets.right, height: rect.height)
    }

    fileprivate func extendStrip(_ sides: UIEdgeInsets) {
      let rect = frame.inset(by: stripInsets)
      stripInsets = sides
      frame = extendedFrame(rect)
    }

    override var accessibilityFrame: CGRect {
      get {
        guard let window, let owner = insetOwner, let id = UInt32(exactly: tag),
          owner.views[id] === self
        else { return super.accessibilityFrame }
        // Indicators retain the full obstruction when padding clears the document.
        // Exclude other indicator margins and refresh space.
        let extra = owner.scrollInsets.applied[id]?.indicators ?? .zero
        let safe = safeAreaInsets
        func edge(_ local: CGFloat, _ reported: CGFloat) -> CGFloat {
          automaticallyAdjustsScrollIndicatorInsets ? local + reported : max(local, reported)
        }
        let inset = UIEdgeInsets(
          top: edge(safe.top, extra.top), left: edge(safe.left, extra.left),
          bottom: edge(safe.bottom, extra.bottom), right: edge(safe.right, extra.right))
        guard inset != .zero else { return super.accessibilityFrame }
        let port = bounds.inset(by: inset)
        guard port.size.width > 0, port.size.height > 0 else { return .zero }
        return UIAccessibility.convertToScreenCoordinates(convert(port, to: window), in: window)
      }
      set { super.accessibilityFrame = newValue }
    }
  }

  // A search field above a list can change the safe area before the keyboard arrives.
  // UIKit clamps the list at that point.
  @MainActor
  struct SearchListOrigin {
    weak var scroll: UIScrollView?
    weak var field: UITextField?
    let size: CGSize
    let y: CGFloat

    init?(_ view: UIScrollView) {
      guard view.canRestoreReader,
        ViewportScrollInsets.Position(view).bottom
      else { return nil }
      scroll = view
      size = view.contentSize
      y = view.contentOffset.y
    }
  }

  private func scrollPolicyHook(_: some UIView, _: UInt32) -> ViewportScrollInsets.Policy? { nil }

  struct ViewportScrollInsets {
    var cover = false
    // Record edge attachment before a smaller contentSize clamps the offset.
    struct Position {
      static let edgeTolerance: CGFloat = 0.5
      var offset: CGPoint
      let leading: CGPoint
      let size: CGSize
      let height: CGFloat
      let atBottom: Bool
      var top, bottom: Bool
      var left, right: Bool
      let sameCardsAtEnd: Bool
      @MainActor init(_ scroll: UIScrollView, sameChildren: Bool = false) {
        offset = scroll.contentOffset
        let inset = scroll.adjustedContentInset
        leading = CGPoint(x: inset.left, y: inset.top)
        size = scroll.contentSize
        height = scroll.bounds.height
        top = offset.y <= -inset.top + Self.edgeTolerance
        atBottom = offset.y >= size.height + inset.bottom - height - Self.edgeTolerance
        bottom = !top && atBottom
        left = offset.x <= -inset.left + Self.edgeTolerance
        right =
          !left && offset.x >= size.width + inset.right - scroll.bounds.width - Self.edgeTolerance
        sameCardsAtEnd =
          right && sameChildren && sameLayoutLength(size.height, height)
          && (scroll as? ViewportScroll)?.stripReader?.end != false
      }

      // Keep the original edge on the untouched axis even if UIKit moved both axes.
      init(horizontal x: Self, vertical y: Self) {
        offset = CGPoint(x: x.offset.x, y: y.offset.y)
        leading = CGPoint(x: x.leading.x, y: y.leading.y)
        size = CGSize(width: x.size.width, height: y.size.height)
        height = y.height
        atBottom = y.atBottom
        top = y.top
        bottom = y.bottom
        left = x.left
        right = x.right
        sameCardsAtEnd = x.sameCardsAtEnd
      }
    }
    struct Policy: Equatable {
      var mode: UIScrollView.ContentInsetAdjustmentBehavior?
      var automaticIndicators = true
      var content = UIEdgeInsets.zero
      var vertical = UIEdgeInsets.zero
      var horizontal = UIEdgeInsets.zero
    }
    static func add(_ a: UIEdgeInsets, _ b: UIEdgeInsets) -> UIEdgeInsets {
      UIEdgeInsets(
        top: a.top + b.top, left: a.left + b.left, bottom: a.bottom + b.bottom,
        right: a.right + b.right)
    }
    struct Contribution: Equatable {
      var policy: Policy?
      var content = UIEdgeInsets.zero
      var indicators = UIEdgeInsets.zero
      var padding = UIEdgeInsets.zero
      var reorder = ReorderClearance(edges: .zero)
      // Indicator adjustment can change without moving the keyboard.
      var keyboardDepth: Float = 0
      var keyboard: Bool { keyboardDepth > 0 }

      // Accessibility still needs the obstruction when indicators have their own margins.
      private func track(_ margin: UIEdgeInsets?) -> UIEdgeInsets {
        guard let margin else { return indicators }
        return policy?.automaticIndicators == true
          ? ViewportScrollInsets.add(indicators, margin) : margin
      }

      @MainActor func replace(_ old: Contribution, on scroll: UIScrollView) {
        func changed(_ value: UIEdgeInsets, _ next: UIEdgeInsets, _ before: UIEdgeInsets)
          -> UIEdgeInsets
        {
          UIEdgeInsets(
            top: value.top + (next.top - before.top),
            left: value.left + (next.left - before.left),
            bottom: value.bottom + (next.bottom - before.bottom),
            right: value.right + (next.right - before.right))
        }
        if content != old.content {
          scroll.contentInset = changed(scroll.contentInset, content, old.content)
        }
        let vertical = track(policy?.vertical)
        let horizontal = track(policy?.horizontal)
        let priorVertical = old.track(old.policy?.vertical)
        let priorHorizontal = old.track(old.policy?.horizontal)
        if vertical != priorVertical {
          scroll.verticalScrollIndicatorInsets = changed(
            scroll.verticalScrollIndicatorInsets, vertical, priorVertical)
        }
        if horizontal != priorHorizontal {
          scroll.horizontalScrollIndicatorInsets = changed(
            scroll.horizontalScrollIndicatorInsets, horizontal, priorHorizontal)
        }
      }
    }
    var applied: [UInt32: Contribution] = [:]
    var beforeWindowChange: [UInt32: Position] = [:]
    struct InspectorReader {
      let id: UInt32
      let visit: UInt64
      let y: CGFloat
      var expected: CGFloat
      let followsEnd: Bool
    }
    var inspectorReader: InspectorReader?
    var floatingSearch: [UInt32: SearchListOrigin] = [:]
    // A nil route names scrolls directly in the window's viewport.
    var routes: [UInt32: UInt32?] = [:]
    var scrolls: [UInt32?: Set<UInt32>] = [:]
    var mounted: [UInt32: Bool] = [:]  // true for the first policy assignment
    mutating func locate(_ id: UInt32, route: UInt32?) {
      let previous = routes[id]
      guard previous != .some(route) else { return }
      floatingSearch[id] = nil
      routes[id] = .some(route)
      if let previous { unlink(id, from: previous) }
      scrolls[route, default: []].insert(id)
      if mounted[id] == nil { mounted[id] = previous == nil }
    }
    mutating func remove(_ id: UInt32) -> Contribution? {
      if let route = routes.removeValue(forKey: id) { unlink(id, from: route) }
      floatingSearch[id] = nil
      mounted.removeValue(forKey: id)
      beforeWindowChange.removeValue(forKey: id)
      if inspectorReader?.id == id { inspectorReader = nil }
      return applied.removeValue(forKey: id)
    }
    private mutating func unlink(_ id: UInt32, from route: UInt32?) {
      scrolls[route]?.remove(id)
      if scrolls[route]?.isEmpty == true { scrolls.removeValue(forKey: route) }
    }
  }
  extension SessionView {
    func acceptScrollPosition(_ scroll: UIScrollView, id: UInt32, axes: UInt32) {
      if let prior = scrollInsets.beforeWindowChange[id] {
        let current = ViewportScrollInsets.Position(scroll)
        scrollInsets.beforeWindowChange[id] = .init(
          horizontal: axes & 1 != 0 ? current : prior,
          vertical: axes & 2 != 0 ? current : prior)
      }
      // Record even an unchanged offset since UIKit can follow either edge at an exact fit.
      if axes & 1 != 0, let strip = scroll as? ViewportScroll, strip.stripReader != nil {
        strip.rememberStripReader(.init(strip))
      }
      if axes & 2 != 0 {
        if scrollInsets.inspectorReader?.id == id { scrollInsets.inspectorReader = nil }
        // A new bottom request can coincide with UIKit’s clamp before the keyboard arrives.
        scrollInsets.floatingSearch[id] = nil
        _ = takeSearchOrigin(self, id, scroll)
      }
    }

    func rememberFloatingSearch(_ field: UITextField) {
      scrollInsets.floatingSearch.removeAll(keepingCapacity: true)
      guard field.returnKeyType == .search,
        let ids = scrollInsets.scrolls[scrollRoute(field)]
      else { return }
      for id in ids {
        guard scrollInsets.applied[id]?.keyboard != true,
          let scroll = views[id] as? UIScrollView,
          overlays(field, scroll),
          var origin = SearchListOrigin(scroll)
        else { continue }
        origin.field = field
        scrollInsets.floatingSearch[id] = origin
      }
    }
    private func overlays(_ field: UITextField, _ scroll: UIScrollView) -> Bool {
      scroll.window === field.window && !scroll.isHidden && !field.isDescendant(of: scroll)
        && scroll.bounds.intersects(field.convert(field.bounds, to: scroll))
    }
    private func takeFloatingSearch(_ id: UInt32, _ scroll: UIScrollView) -> CGFloat? {
      guard let saved = scrollInsets.floatingSearch.removeValue(forKey: id),
        saved.scroll === scroll, saved.size == scroll.contentSize,
        let field = saved.field, field.isFirstResponder, field.returnKeyType == .search,
        let key = UInt32(exactly: field.tag), views[key] === field,
        scrollInsets.routes[id] == .some(scrollRoute(field)), overlays(field, scroll)
      else { return nil }
      return saved.y
    }
    func retireScrollInset(_ id: UInt32, _ view: UIView?, keepingDisplay: Bool) {
      if let port = view as? ViewportScroll {
        port.insetOwner = nil
        port.stripReader = nil
      }
      let old = scrollInsets.remove(id)
      guard !keepingDisplay, let scroll = view as? UIScrollView else { return }
      if let port = scroll as? ViewportScroll, port.stripInsets != .zero { port.extendStrip(.zero) }
      if let old { ViewportScrollInsets.Contribution().replace(old, on: scroll) }
      if let policy = old?.policy {
        if !policy.automaticIndicators { scroll.automaticallyAdjustsScrollIndicatorInsets = true }
        if policy.mode != nil { scroll.contentInsetAdjustmentBehavior = .automatic }
      }
      setHeaderCredit(scroll, 0)
    }
    func locateScrollInset(_ id: UInt32, under parent: UIView) {
      guard let scroll = views[id] as? UIScrollView, !(scroll is UITextView) else { return }
      let route = scrollRoute(parent, detached: scrollInsets.routes[id] ?? nil)
      locateScrollInset(id, scroll, route)
    }
    private func locateScrollInset(_ id: UInt32, _ scroll: UIScrollView, _ route: UInt32?) {
      if let previous = scrollInsets.routes[id], previous != route {
        _ = takeSearchOrigin(self, id, scroll)
      }
      if let port = scroll as? ViewportScroll, port.insetOwner !== self { port.insetOwner = self }
      scrollInsets.locate(id, route: route)
    }
    // Keep the pre-growth sample through bar movement and inspector clamps.
    func recordScrollFrame(
      _ id: UInt32, _ scroll: UIScrollView,
      _ positions: inout [UInt32: ViewportScrollInsets.Position]
    ) {
      guard positions[id] == nil else { return }
      if (scrollInsets.applied[id]?.content ?? .zero) == .zero {
        #if NAV_CHROME
          guard let route = scrollInsets.routes[id] ?? nil, entryByNode[route]?.column == 3,
            chrome(route)?.scroll == id
          else { return }
        #else
          return
        #endif
      }
      positions[id] = .init(scroll)
    }
    #if NAV_CHROME
      private func scrollRoute(_ parent: UIView?, detached: UInt32? = nil) -> UInt32? {
        scrollOwner(parent, detached: detached).route
      }
      private func scrollOwner(_ parent: UIView?, detached: UInt32?) -> (
        route: UInt32?, results: Bool
      ) {
        var ancestor = parent
        while let view = ancestor, view !== self {
          // A result controller keeps its source route when it moves over another page.
          if let route = searchScrollRoute(view) { return (route, true) }
          if let content = view as? SceneContent {
            return (UInt32(exactly: content.tag), false)
          }
          ancestor = view.superview
        }
        // Only reaching the session establishes a move into the document.
        return (ancestor === self ? nil : detached, false)
      }
      private func reconcileScrollRoute(_ id: UInt32, _ scroll: UIScrollView, _ registered: UInt32?)
        -> (route: UInt32?, results: Bool)
      {
        let owner = scrollOwner(scroll.superview, detached: registered)
        if owner.route != registered { locateScrollInset(id, scroll, owner.route) }
        return owner
      }
      private func hasScrollInsetBar(_ route: UInt32?) -> Bool {
        if let route, let bar = chrome(route) { return bar.bar != 2 }
        return false
      }

      // Reflow through a wide split can clamp a sheet’s reader before its inspector attaches.
      private func inspectorPosition(
        _ id: UInt32, _ scroll: UIScrollView, _ route: UInt32?,
        _ prior: ViewportScrollInsets.Position, _ old: UIEdgeInsets, _ padding: UIEdgeInsets
      ) -> ViewportScrollInsets.Position? {
        let held = scrollInsets.inspectorReader
        let reflow = prior.size.width != scroll.contentSize.width
        let resized = reflow || prior.height != scroll.bounds.height
        guard resized || held?.id == id else { return nil }
        if held?.id == id { scrollInsets.inspectorReader = nil }
        guard let route,
          let entry = entryByNode[route], chrome(route)?.scroll == id,
          scroll.canRestoreReader
        else { return nil }
        // A reader at the old end can look interior after UIKit changes the inset.
        let distance = prior.offset.y + prior.leading.y
        let saved: ViewportScrollInsets.InspectorReader? = held.flatMap { reader in
          guard reader.id == id, reader.visit == entry.visit else { return nil }
          let atExpected = !resized && abs(distance - reader.expected) < 0.5
          let clamped = prior.atBottom && distance <= reader.expected + 0.5
          return clamped || atExpected ? reader : nil
        }
        if !reflow {
          let growth = padding.top - old.top + padding.bottom - old.bottom
          guard scroll.contentSize.height == prior.size.height + growth else { return nil }
        }
        if !resized {
          guard entry.column == 3 else { return nil }
          scrollInsets.inspectorReader = saved
        } else if entry.column == 3 {
          let y = saved?.y ?? distance
          let inset = scroll.adjustedContentInset
          let end = scroll.contentSize.height + inset.bottom - scroll.bounds.height
          let limit = max(0, end + inset.top)
          if y > limit + 0.5,
            saved != nil || scroll.contentOffset.y >= end - 0.5
          {
            scrollInsets.inspectorReader = .init(
              id: id, visit: entry.visit, y: y, expected: limit,
              followsEnd: limit > 0.5 || (saved?.followsEnd ?? prior.bottom))
          }
        } else if entry.modal_group == 0 {
          return nil
        }
        // Shrinking from the top can leave a bottom reader beyond the new end.
        guard let held = saved else { return nil }
        var target = prior
        target.top = false
        target.offset.y = held.y - prior.leading.y
        target.bottom = !resized && held.followsEnd
        return target
      }
    #else
      private func scrollRoute(_ parent: UIView?, detached: UInt32? = nil) -> UInt32? { nil }
      private func hasScrollInsetBar(_ route: UInt32?) -> Bool { false }
    #endif
    private func stripSides(
      _ strip: ViewportScroll, _ listCredits: [UInt32: ExactSafeAreaInsets]
    ) -> UIEdgeInsets {
      guard !listCredits.isEmpty,
        strip.contentInsetAdjustmentBehavior == .automatic, strip.transform.isIdentity
      else { return .zero }
      let rect = strip.frame.inset(by: strip.stripInsets)
      guard strip.contentSize.width > rect.width,
        strip.clipsToBounds, strip.layer.mask == nil, strip.layer.cornerRadius == 0,
        let group = strip.superview
      else { return .zero }
      var ancestor: UIView? = group
      while let view = ancestor, view !== self {
        guard view.transform.isIdentity, view.layer.mask == nil else { return .zero }
        if let parent = view as? UIScrollView {
          // Compare the snapped frame and UIKit's insets in the credit's layout units.
          guard let id = UInt32(exactly: parent.tag), views[id] === parent,
            parent.contentSize.width <= parent.bounds.width,
            sameLayoutLength(parent.adjustedContentInset.left, 0),
            sameLayoutLength(parent.adjustedContentInset.right, 0),
            let paid = listCredits[id]
          else { return .zero }
          let safe = parent.safeAreaInsets
          guard safe.left > 0 || safe.right > 0 else { return .zero }
          let local = group.convert(rect, to: parent)
          guard sameLayoutLength(local.minX, safe.left),
            sameLayoutLength(parent.bounds.width - local.maxX, safe.right),
            sameLayoutLength(CGFloat(paid.left), safe.left),
            sameLayoutLength(CGFloat(paid.right), safe.right)
          else { return .zero }
          return UIEdgeInsets(top: 0, left: safe.left, bottom: 0, right: safe.right)
        }
        if view.clipsToBounds { return .zero }
        ancestor = view.superview
      }
      return .zero
    }

    // Change only our share of each inset and keep the same row in view.
    func applyReportedInsets(
      _ positions: [UInt32: ViewportScrollInsets.Position] = [:], within owner: UIView? = nil,
      policies: Set<UInt32> = []
    ) {
      guard let revision = snapshot?.header.revision, revision != 0 else { return }
      // A strip reads its parent’s adjusted insets, so apply the list’s side credit first.
      var listCredits: [UInt32: ExactSafeAreaInsets] = [:]
      var strips: [(UInt32, UInt32?, ViewportScroll, ExactScrollClearance)] = []
      for (id, registered) in scrollInsets.routes {
        guard let scroll = views[id] as? UIScrollView, !(scroll is UITextView) else { continue }
        // A pane can move a mounted group without remounting its scroll views.
        if let owner, !scroll.isDescendant(of: owner) { continue }
        let measured = usesScrollPadding(self) ? scrollPaddingHook(self, revision, id) : nil
        if usesScrollPadding(self) && measured == nil { continue }
        if let measured, scrollInsets.routes.count > 1 {
          if measured.credit.left > 0 || measured.credit.right > 0 {
            listCredits[id] = measured.credit
          } else if let strip = scroll as? ViewportScroll,
            strip.contentSize.height <= strip.bounds.height,
            strip.stripInsets != .zero || strip.contentSize.width > strip.bounds.width
          {
            strips.append((id, registered, strip, measured))
            continue
          }
        }
        apply(id, registered, scroll, measured)
      }
      for (id, registered, strip, measured) in strips {
        apply(id, registered, strip, measured, lists: listCredits)
      }
      func apply(
        _ id: UInt32, _ registered: UInt32?, _ scroll: UIScrollView,
        _ measured: ExactScrollClearance?, lists: [UInt32: ExactSafeAreaInsets] = [:]
      ) {
        #if NAV_CHROME
          let (route, results) = reconcileScrollRoute(id, scroll, registered)
          let updatePolicy =
            route != registered || scrollInsets.mounted[id] == false || policies.contains(id)
        #else
          let route = registered
          let results = false
          let updatePolicy = policies.contains(id)
        #endif
        let reported = scrollTermsHook(self, revision, id)
        if usesScrollTerms(self) && reported == nil { return }
        let terms = reported ?? ExactScrollTerms()
        var overlap = terms.overlap
        let old = scrollInsets.applied[id] ?? .init()
        let policy = scrollPolicyHook(self, id)
        let modeChanged = policy?.mode != old.policy?.mode
        if policy?.automaticIndicators != old.policy?.automaticIndicators {
          let automatic = policy?.automaticIndicators ?? true
          if scroll.automaticallyAdjustsScrollIndicatorInsets != automatic {
            scroll.automaticallyAdjustsScrollIndicatorInsets = automatic
          }
        }
        let padding =
          measured.map {
            UIEdgeInsets(
              top: CGFloat($0.padding.top), left: CGFloat($0.padding.left),
              bottom: CGFloat($0.padding.bottom), right: CGFloat($0.padding.right))
          } ?? .zero
        let marginChanged = (policy?.content ?? .zero) != (old.policy?.content ?? .zero)
        let leadingChanged = padding.left != old.padding.left || padding.top != old.padding.top
        let beforeExchange = marginChanged && leadingChanged ? scroll.adjustedContentInset : nil
        // Resolve the origin once after any transfer of the reported band to UIKit.
        var returning =
          updatePolicy || modeChanged
          ? setScrollPolicy(scroll, id, route, positions[id], policy?.mode, modeChanged) : nil
        #if NAV_CHROME
          // A sheet may still lack its width. Only attached columns recover travel from insets.
          let attached =
            scrollInsets.inspectorReader?.id == id
            && route.flatMap({ entryByNode[$0] })?.column == 3
          if let prior = positions[id] ?? (attached ? .init(scroll) : nil),
            let target = inspectorPosition(id, scroll, route, prior, old.padding, padding)
          {
            returning = target
          }
          defer {
            if let reader = scrollInsets.inspectorReader, reader.id == id,
              attached || positions[id] != nil
            {
              let inset = scroll.adjustedContentInset
              let limit = max(
                0, scroll.contentSize.height + inset.top + inset.bottom - scroll.bounds.height)
              scrollInsets.inspectorReader?.expected =
                reader.followsEnd ? limit : min(limit, reader.y)
            }
          }
        #endif
        if marginChanged, returning == nil {
          returning = positions[id] ?? .init(scroll)
        }
        if owner != nil && updatePolicy { scrollInsets.mounted[id] = nil }
        defer {
          if let returning {
            restoreScrollOrigin(scroll, returning, rebase: true)
          }
        }
        var resizedStrip = false
        if measured != nil, let port = scroll as? ViewportScroll {
          let sides = stripSides(port, lists)
          let changing = sides != port.stripInsets
          if changing {
            returning =
              scrollInsets.beforeWindowChange.removeValue(forKey: id)
              ?? returning ?? positions[id] ?? .init(scroll)
          }
          if changing || port.stripReader != nil {
            port.stripPosition(sides, &returning)
          }
          // Growing the document before its pane can make an end reader look interior.
          if let prior = positions[id], prior.sameCardsAtEnd, port.canRestoreStrip,
            port.bounds.height > prior.height,
            sameLayoutLength(port.contentSize.height, port.bounds.height),
            port.contentSize.width > prior.size.width
          {
            port.stripReader = nil
            resizedStrip = true
            returning = prior
          }
          if changing { port.extendStrip(sides) }
          // If a group stops inset propagation, include the missing clearance for indicators too.
          overlap.left = max(overlap.left, Float(sides.left))
          overlap.right = max(overlap.right, Float(sides.right))
        }
        let bottom = max(overlap.bottom, terms.keyboard.bottom - terms.reach.bottom)
        let before = scroll.adjustedContentInset
        let own = scroll.contentInset
        let safe = scroll.safeAreaInsets
        // Keep refresh space separate from UIKit’s share of the safe area.
        func remainder(_ covered: UIEdgeInsets, trimExcess: Bool = false) -> UIEdgeInsets {
          func edge(_ reported: Float, _ native: CGFloat) -> CGFloat {
            let paid = max(0, native)
            // A matching Float report includes UIKit’s entire fractional edge.
            if reported == Float(paid) { return 0 }
            let difference = CGFloat(reported) - paid
            return trimExcess ? difference : max(0, difference)
          }
          return UIEdgeInsets(
            top: edge(overlap.top, covered.top), left: edge(overlap.left, covered.left),
            bottom: edge(bottom, covered.bottom), right: edge(overlap.right, covered.right))
        }
        let native = UIEdgeInsets(
          top: min(safe.top, before.top - own.top), left: min(safe.left, before.left - own.left),
          bottom: min(safe.bottom, before.bottom - own.bottom),
          right: min(safe.right, before.right - own.right))
        // Sibling lists can retain a previous bar’s safe area. With an explicit policy,
        // remove excess safe area while preserving refresh space.
        var content = remainder(native, trimExcess: policy != nil)
        var deducted = UIEdgeInsets.zero
        if let measured {
          let paid = measured.credit
          // Credit document padding only against its safe edge, preserving refresh space.
          func credit(_ value: Float, _ overlap: Float, _ native: CGFloat) -> CGFloat {
            min(CGFloat(value), policy == nil ? max(CGFloat(overlap), native) : CGFloat(overlap))
          }
          deducted = UIEdgeInsets(
            top: credit(paid.top, overlap.top, native.top),
            left: credit(paid.left, overlap.left, native.left),
            bottom: credit(paid.bottom, bottom, native.bottom),
            right: credit(paid.right, overlap.right, native.right))
          content.top -= deducted.top
          content.left -= deducted.left
          content.bottom -= deducted.bottom
          content.right -= deducted.right
        }
        #if NAV_CHROME
          // Count the clear bar once even if the named scroller has matching padding.
          if let route, let bar = chrome(route),
            bar.mode == 2, bar.scroll == id, bar.bar != 2
          {
            deducted.top = max(CGFloat(overlap.top), native.top)
            content.top = -max(0, native.top)
          }
        #endif
        if let policy {
          let margin = policy.content
          content = ViewportScrollInsets.add(content, margin)
          // A negative margin changes travel but cannot expose a covered edge.
          if overlap.top > 0 { deducted.top -= min(0, margin.top) }
          if overlap.left > 0 { deducted.left -= min(0, margin.left) }
          if bottom > 0 { deducted.bottom -= min(0, margin.bottom) }
          if overlap.right > 0 { deducted.right -= min(0, margin.right) }
        }
        let indicators =
          remainder(scroll.automaticallyAdjustsScrollIndicatorInsets ? safe : .zero)
        let next = ViewportScrollInsets.Contribution(
          policy: policy, content: content, indicators: indicators, padding: padding,
          reorder: ReorderClearance(edges: deducted),
          keyboardDepth: bottom > overlap.bottom ? bottom : 0)
        // A padding exchange can change the pin’s credit without changing the inset.
        defer { setHeaderCredit(scroll, deducted.top) }
        guard old != next else {
          if returning != nil { refitScrollWidth(self, scroll, id, shrinkOnly: false) }
          return
        }
        var position =
          scrollInsets.beforeWindowChange.removeValue(forKey: id) ?? returning ?? positions[id]
          ?? .init(scroll)
        scrollInsets.applied[id] = next == .init() ? nil : next
        next.replace(old, on: scroll)
        let after = scroll.adjustedContentInset
        if after.left != before.left || after.right != before.right || marginChanged {
          refitScrollWidth(self, scroll, id, shrinkOnly: false)
        }
        // The docked keyboard can settle before this port receives its new inset.
        defer {
          if next.keyboard {
            revealEditor(
              self, scroll, old.keyboard ? CGFloat(old.keyboardDepth) : nil, CGFloat(bottom))
          }
        }
        guard next.content != old.content || padding != old.padding else { return }
        let rebase = returning != nil
        returning = nil
        let floatingY = next.keyboard && !old.keyboard ? takeFloatingSearch(id, scroll) : nil
        let searchY =
          terms.keyboard.bottom > 0 && content.bottom > old.content.bottom
          ? takeSearchOrigin(self, id, scroll) ?? floatingY : nil
        var shift = CGPoint(x: padding.left - old.padding.left, y: padding.top - old.padding.top)
        // Follow the end on clearance changes. Appends need an explicit scroll request.
        let width = position.size.width + shift.x + (padding.right - old.padding.right)
        let height = position.size.height + shift.y + (padding.bottom - old.padding.bottom)
        if position.right && scroll.contentSize.width > width && !resizedStrip {
          position.right = false
        }
        if position.bottom && scroll.contentSize.height > height {
          position.bottom = false
        }
        // UIKit can move a reader with its bar after sampling. Only padding or a bar credit
        // transfers the leading edge, even if the owner briefly reports a positive remainder.
        func followsNative(_ prior: CGFloat, _ next: CGFloat, _ paid: CGFloat) -> Bool {
          prior == next || (paid == 0 && prior >= 0 && next >= 0)
        }
        if !rebase {
          if shift.x == 0 && followsNative(old.content.left, content.left, padding.left) {
            shift.x = position.leading.x - before.left
          }
          // Account for movement before the bar disables adjustment during a padding exchange.
          let followTop = shift.y != 0 || followsNative(old.content.top, content.top, padding.top)
          if followTop {
            // A result can lose its title for one report while changing stacks on the same route.
            if results, old.content.top != content.top, !marginChanged,
              old.padding.top == 0, padding.top == 0
            {
              shift.y = position.leading.y - after.top
            } else {
              shift.y += position.leading.y - before.top
            }
          }
        }
        restoreScrollOrigin(
          scroll, position, rebase: rebase, shift: shift, searchY: searchY,
          beforeExchange: beforeExchange)
      }
      if owner == nil { scrollInsets.mounted.removeAll(keepingCapacity: true) }
    }
    func applyScrollInsets(
      cover: Bool, barChanges: [UInt32], positions: [UInt32: ViewportScrollInsets.Position] = [:],
      checkRoutes: Bool = false
    ) {
      // A cover viewport already owns safe-area placement, including reported scroll terms.
      if usesScrollTerms(self) && !cover && !scrollInsets.cover {
        applyReportedInsets(positions)
        return
      }
      var affected = Set(scrollInsets.mounted.keys)
      if cover != scrollInsets.cover {
        for (route, ids) in scrollInsets.scrolls where !hasScrollInsetBar(route) {
          affected.formUnion(ids)
        }
      }
      for route in barChanges where cover || scrollInsets.cover {
        if let ids = scrollInsets.scrolls[route] { affected.formUnion(ids) }
      }
      scrollInsets.cover = cover
      if (snapshot?.header.revision ?? 0) != 0,
        usesScrollTerms(self)
          || (usesScrollPadding(self) && (cover || !scrollInsets.applied.isEmpty))
      {
        applyReportedInsets(positions, policies: affected)
        return
      }
      #if NAV_CHROME
        // A moved ancestor can leave a list outside the mount and bar sets.
        if checkRoutes {
          for (id, registered) in scrollInsets.routes {
            guard let scroll = views[id] as? UIScrollView, !(scroll is UITextView) else { continue }
            if reconcileScrollRoute(id, scroll, registered).route != registered {
              affected.insert(id)
            }
          }
        }
      #endif
      for id in affected {
        guard let scroll = views[id] as? UIScrollView, !(scroll is UITextView),
          let route = scrollInsets.routes[id]
        else { continue }
        if let previous = setScrollPolicy(scroll, id, route, positions[id]) {
          restoreScrollOrigin(scroll, previous, rebase: true)
        }
      }
      scrollInsets.mounted.removeAll(keepingCapacity: true)
    }
    private func setScrollPolicy(
      _ scroll: UIScrollView, _ id: UInt32, _ route: UInt32?,
      _ saved: ViewportScrollInsets.Position?,
      _ authored: UIScrollView.ContentInsetAdjustmentBehavior? = nil, _ changed: Bool = false
    ) -> ViewportScrollInsets.Position? {
      let cover = scrollInsets.cover
      let never = cover && !hasScrollInsetBar(route)
      let policy = authored ?? (never ? .never : .automatic)
      let mount = scrollInsets.mounted[id]
      let created = mount == true
      let moved = mount == false
      let write = created || scroll.contentInsetAdjustmentBehavior != policy
      // A route can change its leading clearance even with the same policy.
      let rebase = moved || (write && !created && (changed || policy == .automatic))
      let previous = rebase ? (saved ?? .init(scroll)) : nil
      guard write else { return previous }
      scroll.contentInsetAdjustmentBehavior = policy
      #if DEVELOPMENT
        operationWork["scroll-inset-writes", default: 0] += 1
      #endif
      return previous
    }
    func restoreBarReader(_ scroll: UIScrollView, _ prior: ViewportScrollInsets.Position) {
      guard prior.size.height == scroll.contentSize.height else { return }
      let live = ViewportScrollInsets.Position(scroll)
      let lost = prior.offset.y + prior.leading.y - live.offset.y - live.leading.y
      if prior.bottom ? !live.bottom : lost > 0.5 {
        restoreScrollOrigin(scroll, prior, rebase: true)
      }
    }
    private func restoreScrollOrigin(
      _ scroll: UIScrollView, _ position: ViewportScrollInsets.Position,
      rebase: Bool, shift: CGPoint = .zero, searchY: CGFloat? = nil,
      beforeExchange: UIEdgeInsets? = nil
    ) {
      // Leave a live pull or momentum with UIKit, including elastic offsets.
      guard scroll.canRestoreReader else { return }
      let after = scroll.adjustedContentInset
      var offset = position.offset
      if rebase {
        // On padded axes keep only UIKit’s earlier movement. Elsewhere keep distance from rest.
        let before = beforeExchange ?? after
        offset.x += position.leading.x - (shift.x == 0 ? after.left : before.left)
        offset.y += position.leading.y - (shift.y == 0 ? after.top : before.top)
      }
      // Compensate on both axes when moving clearance into document padding shifts the rows.
      func resolve(_ value: CGFloat, _ start: Bool, _ end: Bool, _ low: CGFloat, _ high: CGFloat)
        -> CGFloat
      {
        if start { return low }
        if end { return max(low, high) }
        return max(low, min(high, value))
      }
      let origin = position.bottom ? searchY : nil
      let restored = CGPoint(
        x: resolve(
          offset.x + shift.x, position.left, position.right,
          -after.left, scroll.contentSize.width + after.right - scroll.bounds.width),
        y: resolve(
          (origin ?? offset.y) + shift.y, position.top,
          position.bottom && origin == nil,
          -after.top, scroll.contentSize.height + after.bottom - scroll.bounds.height))
      let current = scroll.contentOffset
      if !sameLayoutLength(restored.x, current.x) || !sameLayoutLength(restored.y, current.y) {
        scroll.contentOffset = restored
        #if DEVELOPMENT
          if rebase { operationWork["scroll-origin-writes", default: 0] += 1 }
        #endif
      }
    }
  }
#endif
extension SessionView {
  var viewportCover: Bool {
    session.map(exact_session_viewport_cover) ?? false
  }
  func fitViewport(cover: Bool) {
    var at: UIResponder? = self
    while let responder = at, !(responder is ScreenController) {
      at = responder.next
    }
    (at as? ScreenController)?.fitViewport(self, cover: cover)
  }

  func prepareOpeningViewport() -> String? {
    fitViewport(cover: viewportCover)
    prepareFoldHost(self)
    layoutIfNeeded()
    return reportViewport(publish: false)
  }

  func scheduleViewportUpdate() {
    #if SCROLL
      // Save padded readers before UIKit adjusts insets ahead of the window sample.
      if usesScrollPadding(self), !scrollInsets.applied.isEmpty,
        scrollInsets.beforeWindowChange.isEmpty, safeAreaInsets != viewportInsets
      {
        for (id, value) in scrollInsets.applied where value.padding != .zero {
          guard let scroll = views[id] as? UIScrollView,
            scroll.contentInsetAdjustmentBehavior != .never, scroll.canRestoreReader
          else { continue }
          scrollInsets.beforeWindowChange[id] = .init(scroll)
        }
      }
    #endif
    guard !viewportUpdatePending else { return }
    viewportUpdatePending = true
    DispatchQueue.main.async { [weak self] in self?.publishPendingViewport() }
  }

  func publishPendingViewport(forKeyboard: Bool = false) {
    guard viewportUpdatePending else { return }
    if forKeyboard {
      // Only a height change belongs to the keyboard. Let rotation and new safe areas settle.
      let size = contentRect.size
      guard !applyingFieldRevision, size.width == viewport.width, size.height != viewport.height
      else { return }
    } else {
      window?.layoutIfNeeded()
      layoutIfNeeded()
    }
    viewportUpdatePending = false
    #if SCROLL
      defer { scrollInsets.beforeWindowChange.removeAll(keepingCapacity: true) }
    #endif
    #if RESIDENT
      guard hostStarted, snapshot?.header.revision != 0 else { return }
    #endif
    if let error = reportViewport(publish: true) { return refuse(error) }
    if sampleViewGeometry(self) { take() }
  }

  private func reportViewport(publish: Bool) -> String? {
    guard let session, window != nil else {
      return publish ? nil : "attach the session view to a window before opening"
    }
    // Flushing layout before reading view-local insets lets two rotations restore the held pair.
    let (size, insets) = (contentRect.size, safeAreaInsets)
    let font = Float(
      UIFont.preferredFont(forTextStyle: .body, compatibleWith: traitCollection).pointSize)
    guard size.width > 0, size.height > 0 else {
      return publish ? nil : "lay out a positive viewport before opening"
    }
    let changed = size != viewport || font != self.font || insets != viewportInsets
    let sample = ExactSafeAreaInsets(
      top: Float(insets.top), right: Float(insets.right),
      bottom: Float(insets.bottom), left: Float(insets.left))
    func send() -> Int32? {
      #if DEVELOPMENT
        if changed { operationWork["viewport-updates", default: 0] += 1 }
      #endif
      return sendViewportSample(self, session, size, font, sample, changed)
    }
    guard let result = send() else { return nil }
    guard result >= 0 else { return sessionError() }
    let previous = viewport
    viewport = size
    self.font = font
    viewportInsets = insets
    if publish && result > 0 { take() }
    if publish && previous != size && rotatingFrom == nil && acknowledgement == nil {
      settleWindowPlacement(self, from: previous)
    }
    if publish { refreshScrollTerms(self) }
    return nil
  }
}

// Default zero-cost viewport sample hooks when `FoldHost.swift` is not linked (`P9`).
// Plans that select fold/env/regions emit concrete `SessionView` overrides in `Links.swift`.
private func prepareFoldHost(_: some UIView) {}
private func settleWindowPlacement(_: some UIView, from _: CGSize) {}

@inline(__always)
private func sendViewportSample<T: UIView>(
  _: T,
  _ session: UnsafeMutableRawPointer,
  _ size: CGSize,
  _ font: Float,
  _ insets: ExactSafeAreaInsets,
  _ changed: Bool
) -> Int32? {
  guard changed else { return nil }
  return exact_session_resize_with_insets(
    session, Float(size.width), Float(size.height), font, insets)
}

@inline(__always) func refreshScrollTerms<T: UIView>(_: T, within: UIView? = nil) {}
private func usesScrollTerms(_: some UIView) -> Bool { false }
private func scrollTermsHook(_: some UIView, _: UInt64, _: UInt32) -> ExactScrollTerms? { nil }
private func revealEditor(_: some UIView, _: UIScrollView, _: CGFloat?, _: CGFloat) {}
private func takeSearchOrigin(_: some UIView, _: UInt32, _: UIScrollView) -> CGFloat? { nil }
private func setHeaderCredit(_: some UIScrollView, _: CGFloat) {}
@inline(__always) func usesScrollPadding<T: UIView>(_: T) -> Bool { false }
private func scrollPaddingHook(_: some UIView, _: UInt64, _: UInt32) -> ExactScrollClearance? {
  nil
}

private func searchScrollRoute<T: UIView>(_ view: T) -> UInt32? { nil }

private func sampleViewGeometry(_: some UIView) -> Bool { false }
private func refitScrollWidth(_: some UIView, _: UIScrollView, _: UInt32, shrinkOnly: Bool) {}

@MainActor
func isFixedCoverViewport(_ session: SessionView) -> Bool {
  session.bounds.size == session.viewport && session.viewportCover
}
