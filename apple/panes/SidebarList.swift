import UIKit

@MainActor final class SidebarLists {
  fileprivate var inspectorScroll: UInt32 = 0
  fileprivate var inspectorCards: [UInt32: UIView] = [:]
  fileprivate var columns: [ObjectIdentifier: SidebarColumn] = [:]
}

// A window item wraps one complete section. A spacer has no children.
@MainActor private func groupedSections(_ scene: Snapshot, _ scroll: UInt32) -> [UInt32] {
  scene.children(scroll).map { child in
    scene.role(child) == .listitem ? scene.children(child).first ?? child : child
  }
}

@available(iOS 26.0, *)
@MainActor func sidebarSelectionState(_ row: UIView) -> UICellConfigurationState {
  let traits = row.traitCollection.modifyingTraits { $0.listEnvironment = .sidebar }
  var state = UICellConfigurationState(traitCollection: traits)
  state.isSelected = true
  return state
}

@MainActor private final class SidebarColumn {
  weak var primary: UINavigationController?
  weak var detail: UINavigationController?
  weak var page: UIView?
  private weak var content: UIView?
  private var saved: (UIColor?, Bool)?
  var scroll: UInt32 = 0
  var flags: UInt32 = 0
  var visit: UInt64?
  var detailNode: UInt32?
  var fills = Set<UInt32>()
  var cards = Set<UInt32>()
  private var disclosures: [UInt32: UIView] = [:]
  private(set) var highlight: UIView?
  private var count = SidebarCount()
  private var addedTrait = false

  // UIKit asks the ancestor for rotors and may keep one across a navigation.
  // Resolve both stops again when the user turns it.
  func connect(_ next: UINavigationController?) {
    guard #available(iOS 26.0, *), detail !== next else { return }
    detail?.viewIfLoaded?.accessibilityCustomRotorsBlock = nil
    detail = next
    guard let next else {
      primary?.viewIfLoaded?.accessibilityCustomRotorsBlock = nil
      return
    }
    let rotor = UIAccessibilityCustomRotor(name: "Sidebar and detail") { [weak self] query in
      guard let (row, control) = self?.stops() else { return nil }
      let forward = query.searchDirection == .next
      let item: UIAccessibilityCustomRotorItemResult? = query.currentItem
      guard item?.targetElement === (forward ? row : control) else { return nil }
      return UIAccessibilityCustomRotorItemResult(
        targetElement: forward ? control : row, targetRange: nil)
    }
    for nav in [primary, next] {
      nav?.view.accessibilityCustomRotorsBlock = { [weak self] in
        self?.stops() == nil ? nil : [rotor]
      }
    }
  }

  @available(iOS 26.0, *)
  private func stops() -> (UIView, NSObject)? {
    guard let primary, let detail, let row = highlight?.superview,
      primary.presentedViewController == nil, detail.presentedViewController == nil,
      primary.topViewController?.viewIfLoaded === page,
      row.isAccessibilityElement, !row.accessibilityTraits.contains(.notEnabled),
      primary.splitViewController?.isCollapsed != true,
      primary.splitViewController?.isShowing(.primary) != false,
      primary.splitViewController?.isShowing(.secondary) != false,
      primary.splitViewController?.displayMode != .oneOverSecondary,
      !hasModal(primary.topViewController?.viewIfLoaded),
      let window = row.window, visible(row, in: window),
      let page = detail.topViewController?.viewIfLoaded, visible(page, in: window), !hasModal(page)
    else { return nil }
    guard let control = firstControl(children(of: page), in: window) else { return nil }
    return (row, control)
  }

  // Exact scopes a page’s accessibility tree to the open inline dialog.
  private func hasModal(_ page: UIView?) -> Bool {
    let first = page?.accessibilityElements?.first as? NSObject
    return page?.accessibilityViewIsModal == true || first?.accessibilityViewIsModal == true
  }

  private func children(of element: NSObject) -> [Any] {
    if let children = element.accessibilityElements { return children }
    if let table = element as? UITableView { return table.visibleCells }
    return (element as? UIView)?.subviews ?? []
  }

  private func visible(_ view: UIView, in window: UIWindow) -> Bool {
    view.window === window
      && !sequence(first: view, next: \.superview).contains {
        $0.isHidden || $0.accessibilityElementsHidden || $0.alpha <= 0.01
      }
  }

  private func firstControl(_ elements: [Any], in window: UIWindow) -> NSObject? {
    for case let element as NSObject in elements {
      let traits = element.accessibilityTraits
      if element.accessibilityElementsHidden || traits.contains(.notEnabled) { continue }
      if let view = element as? UIView, !visible(view, in: window) { continue }
      if element.isAccessibilityElement {
        if let control = element as? UIControl {
          if control.isEnabled && control.isUserInteractionEnabled { return control }
        } else if let area = element as? UITextView {
          if area.isEditable && area.isUserInteractionEnabled { return area }
        } else if !traits.intersection([.button, .link, .adjustable]).isEmpty {
          return element
        }
      } else if let found = firstControl(children(of: element), in: window) {
        return found
      }
    }
    return nil
  }

  func mount(_ next: UIView?) {
    guard next !== content else { return }
    if let saved {
      content?.backgroundColor = saved.0
      content?.isOpaque = saved.1
    }
    content = next
    saved = next.map { ($0.backgroundColor, $0.isOpaque) }
    next?.backgroundColor = .clear
    next?.isOpaque = false
  }

  func applySelectionTrait(_ row: UIView) {
    addedTrait = !row.accessibilityTraits.contains(.selected)
    if addedTrait { row.accessibilityTraits.insert(.selected) }
  }

  func select(_ row: UIView?, in list: UIScrollView?) {
    if let highlight, let row, highlight.superview === row {
      if addedTrait { row.accessibilityTraits.insert(.selected) }
      return
    }
    if addedTrait { highlight?.superview?.accessibilityTraits.remove(.selected) }
    highlight?.removeFromSuperview()
    highlight = nil
    guard #available(iOS 26.0, *), let row else { return }
    applySelectionTrait(row)
    let config = UIBackgroundConfiguration.listCell().updated(for: sidebarSelectionState(row))
    let plate = UIView(frame: row.bounds)
    plate.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    plate.isUserInteractionEnabled = false
    plate.backgroundColor = config.resolvedBackgroundColor(for: row.tintColor)
    plate.layer.cornerRadius = config.cornerRadius
    plate.layer.cornerCurve = .continuous
    row.insertSubview(plate, at: 0)
    highlight = plate
    // The scroll view gets its content size at the end of the scene update.
    DispatchQueue.main.async { [weak plate, weak list] in
      guard let row = plate?.superview, let list, row.isDescendant(of: list) else { return }
      let rect = row.convert(row.bounds, to: list)
      if !list.bounds.inset(by: list.adjustedContentInset).contains(rect) {
        list.scrollRectToVisible(rect, animated: false)
      }
    }
  }

  func display(
    _ host: SessionView, _ scene: Snapshot, _ next: UIView?, _ chrome: ExactSceneChrome?,
    _ destination: ExactSceneEntry?
  ) {
    page = next
    flags = chrome?.implicit_backgrounds ?? 0
    scroll = chrome?.scroll ?? 0
    visit = destination?.visit
    detailNode = destination?.node
    let oldCards = cards
    let oldFills = fills
    cards.removeAll(keepingCapacity: true)
    fills.removeAll(keepingCapacity: true)
    var arrows: [UInt32: UIView] = [:]
    var selection = SidebarSelection(scene, destination)
    if scroll != 0 {
      for section in groupedSections(scene, scroll) {
        for card in scene.children(section) {
          for id in scene.children(card) {
            guard let site: ExactSceneSite = scene.row(id, .site), site.grouped_edges & 1 != 0
            else {
              continue
            }
            cards.insert(card)
            let id = SidebarCount.link(scene, id)
            guard SidebarSelection.destination(scene, id) else { continue }
            selection.consider(scene, id)
            let children = scene.children(id)
            if children.count > 1, let tail = children.last,
              let child = scene.node(tail), groupedSymbol(scene, child),
              plainSymbol(host.currentImageSource(scene, tail)) == "chevron.forward",
              let arrow = host.views[tail], !arrow.isHidden || disclosures[tail] === arrow
            {
              arrows[tail] = arrow
            }
          }
        }
      }
    }
    for (id, view) in disclosures where arrows[id] !== view { view.isHidden = false }
    for view in arrows.values where !view.isHidden { view.isHidden = true }
    disclosures = arrows
    let selected = selection.selected
    count.select(host, scene, selected)
    select(selected.flatMap { host.views[$0] }, in: host.views[scroll] as? UIScrollView)
    mount(cards.isEmpty ? nil : next)
    if !cards.isEmpty, let chrome, let next {
      fills = cards
      if chrome.implicit_backgrounds & 1 != 0 { fills.insert(UInt32(next.tag)) }
      if chrome.implicit_backgrounds & 2 != 0 { fills.insert(scroll) }
    }
    // A fold changes ownership even if every scene paint row stayed identical.
    for id in oldFills.symmetricDifference(fills) { host.style(id) }
    host.groupedLines.draw(host, scene, oldCards.symmetricDifference(cards))
  }
}

// A sheet changes the input gates and rebuilds the scene traits without moving the highlight.
@MainActor func applySidebarSelection(_ host: SessionView, _ view: UIView) {
  for column in host.groupedLines.sidebars.columns.values where column.highlight?.superview === view
  {
    column.applySelectionTrait(view)
  }
}

@MainActor func refreshSidebar(
  _ host: SessionView, _ primary: UINavigationController,
  _ detail: UINavigationController?, force: Bool
) {
  guard let scene = host.snapshot else { return }
  let lists = host.groupedLines.sidebars
  let key = ObjectIdentifier(primary)
  guard let detail, let content = primary.topViewController?.viewIfLoaded,
    let id = UInt32(exactly: content.tag), let chrome = host.chrome(id), chrome.scroll != 0,
    let site: ExactSceneSite = scene.row(chrome.scroll, .site), site.grouped_edges & (1 << 13) != 0
  else {
    if let column = lists.columns.removeValue(forKey: key) {
      column.connect(nil)
      column.display(host, scene, nil, nil, nil)
    }
    return
  }
  let entry = detail.viewControllers.first?.viewIfLoaded.flatMap { view in
    UInt32(exactly: view.tag).flatMap { host.entryByNode[$0] }
  }
  let column = lists.columns[key] ?? SidebarColumn()
  if column.primary !== primary {
    column.primary = primary
    lists.columns[key] = column
  }
  column.connect(detail)
  if force || column.page !== content || column.scroll != chrome.scroll
    || column.flags != chrome.implicit_backgrounds || column.visit != entry?.visit
  {
    column.display(host, scene, content, chrome, entry)
  }
}

// Only the compiler's card enclosing a marked row gets the system background.
// Keep the color dynamic so UIKit can resolve it against the inspector material.
@MainActor func refreshInspectorCards(
  _ host: SessionView, _ scroll: UInt32, force: Bool = false
) {
  let lists = host.groupedLines.sidebars
  guard force || lists.inspectorScroll != scroll else { return }
  var cards = Set<UInt32>()
  if scroll != 0, let scene = host.snapshot {
    for section in groupedSections(scene, scroll) {
      for card in scene.children(section) {
        if scene.children(card).contains(where: { row in
          guard let site: ExactSceneSite = scene.row(row, .site) else { return false }
          return site.grouped_edges & 1 != 0
        }) {
          cards.insert(card)
        }
      }
    }
  }
  lists.inspectorScroll = scroll
  for id in cards.symmetricDifference(lists.inspectorCards.keys) {
    if let plate = lists.inspectorCards.removeValue(forKey: id) {
      plate.removeFromSuperview()
    } else {
      let plate = UIView()
      plate.isUserInteractionEnabled = false
      plate.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      plate.backgroundColor = .secondarySystemGroupedBackground
      lists.inspectorCards[id] = plate
    }
    host.style(id)
  }
}

@MainActor func resetInspectorCard(_ host: SessionView, _ id: UInt32, _ view: UIView) {
  SidebarCount.reset(view)
  if let plate = host.groupedLines.sidebars.inspectorCards[id], plate.superview === view {
    plate.removeFromSuperview()
  }
}

@MainActor func updateSidebars(
  _ host: SessionView, _ touched: Set<UInt32>, _ ancestors: Set<UInt32>, _ revision: SceneRevision
) {
  let lists = host.groupedLines.sidebars
  if lists.inspectorScroll != 0, ancestors.contains(lists.inspectorScroll) {
    refreshInspectorCards(host, lists.inspectorScroll, force: true)
  }
  for column in lists.columns.values {
    guard let primary = column.primary else { continue }
    // Moving the viewport alone leaves the card contents and selection intact.
    let descendants = ancestors.contains(column.scroll)
    if let node = column.detailNode,
      touched.contains(node) || revision.route_sources.contains(where: { $0.node == node })
    {
      refreshSidebar(host, primary, column.detail, force: true)
    } else if descendants || touched.contains(column.scroll)
      || column.page.map({ touched.contains(UInt32($0.tag)) }) == true
    {
      refreshSidebar(host, primary, column.detail, force: descendants)
    }
  }
}

@MainActor func sidebarCard(_ host: SessionView, _ id: UInt32) -> Bool {
  host.groupedLines.sidebars.columns.values.contains { $0.cards.contains(id) }
}

@MainActor func adjustSidebarPaint(
  _ host: SessionView, _ id: UInt32, _ paint: inout ExactScenePaint
) {
  let lists = host.groupedLines.sidebars
  if let plate = lists.inspectorCards[id], let card = host.views[id] {
    if plate.superview !== card {
      plate.frame = card.bounds
      card.insertSubview(plate, at: 0)
    }
    plate.layer.cornerRadius = CGFloat(paint.top_left_x)
  } else if !lists.columns.values.contains(where: { $0.fills.contains(id) }) {
    return
  }
  paint.background_light = 0
  paint.background_dark = 0
}
