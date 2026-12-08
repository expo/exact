// Protects retained `UITabBarItem`s across Exact's retiring `UITabBarController`
// handoff and teardown so later `title`/`badgeValue` writes never hit UIKit's
// dangling unowned bar reference (`swift_abortRetainUnowned` on iOS 27.2).
// Uses only documented UIKit public APIs (no KVO on UIKit properties, no
// cross-scene view scans, and no mutation of unrelated controllers).
// Note (AGENTS.md): if app code inside `tabContainer(_:)` puts an offered item
// into a local scratch `UITabBar`, frees that bar, and writes `item.title`
// before returning to Exact, no Apple public API allows Exact to intercept
// UIKit's `UITabBarItem` setter between those two lines of app code; once
// `tabContainer(_:)` returns, Exact repairs the item before touching it.
#if os(iOS) || os(tvOS)
import ObjectiveC
import UIKit
import ExactKit

private final class WeakTabBarItemBox {
    weak var item: UITabBarItem?
    init(_ item: UITabBarItem) { self.item = item }
}

private final class RetiredTabBarBox {
    var bar: UITabBar
    init(_ bar: UITabBar) { self.bar = bar }
}

/// Associated directly onto Exact's retiring `UITabBar` or an owned standalone `UITabBar`
/// without retaining it so its lifetime is never extended. When the bar deallocates, any
/// still-live items not held by `owner`'s other live bars are rebound onto a fresh plain
/// empty offscreen `UITabBar` without scanning other scenes or mutating other controllers.
private final class RetiredTabBarDeallocGuard {
    var items: [WeakTabBarItemBox]
    weak var owner: UIViewController?
    let guardedBarID: ObjectIdentifier

    init(items: [UITabBarItem], bar: UITabBar, owner: UIViewController? = nil) {
        self.items = items.map(WeakTabBarItemBox.init)
        self.owner = owner
        self.guardedBarID = ObjectIdentifier(bar)
    }

    func merge(_ additions: [UITabBarItem], owner: UIViewController? = nil) {
        if let owner { self.owner = owner }
        items.removeAll { $0.item == nil }
        var seen = Set(items.compactMap(\.item).map(ObjectIdentifier.init))
        for item in additions where seen.insert(ObjectIdentifier(item)).inserted {
            items.append(WeakTabBarItemBox(item))
        }
    }

    deinit {
        let live = items.compactMap(\.item)
        let savedOwner = owner
        let deadBarID = guardedBarID
        guard !live.isEmpty else { return }
        let rebind = { @MainActor in
            let ownedIDs = savedOwner.map { NavigationHost.ownedBarItemIDs(in: $0, excludingBarID: deadBarID) } ?? []
            let needsRebind = live.filter { !ownedIDs.contains(ObjectIdentifier($0)) }
            NavigationHost.rebindRetiredTabBarItems(needsRebind)
            if let savedOwner {
                let remaining = live.filter { ownedIDs.contains(ObjectIdentifier($0)) }
                if !remaining.isEmpty {
                    NavigationHost.refreshOwnedStandaloneTabBars(in: savedOwner, items: remaining, excludingBarID: deadBarID)
                    if let tbc = savedOwner as? UITabBarController, ObjectIdentifier(tbc.tabBar) != deadBarID {
                        let remainingIDs = Set(remaining.map(ObjectIdentifier.init))
                        let matchingStacks = (tbc.viewControllers ?? []).filter {
                            $0.tabBarItem.map { remainingIDs.contains(ObjectIdentifier($0)) } == true
                        }
                        if !matchingStacks.isEmpty { NavigationHost.reclaimTabBarItems(matchingStacks, in: tbc) }
                        #if os(iOS)
                        if (tbc.viewControllers?.count ?? 0) > 5,
                           let moreItem = tbc.moreNavigationController.tabBarItem,
                           remainingIDs.contains(ObjectIdentifier(moreItem)) {
                            NavigationHost.reclaimMoreTabBarItem(in: tbc)
                        }
                        #endif
                    }
                }
            }
        }
        if Thread.isMainThread {
            MainActor.assumeIsolated(rebind)
        } else {
            DispatchQueue.main.async { MainActor.assumeIsolated(rebind) }
        }
    }
}

private nonisolated(unsafe) var retiredTabBarsKey: UInt8 = 0
private nonisolated(unsafe) var retiredTabBarGuardKey: UInt8 = 0

extension NavigationHost {
    static func collectTabBarItems(_ navs: [UIViewController], in container: UITabBarController) -> [UITabBarItem] {
        var items: [UITabBarItem] = []
        mergeTabBarItems(navs.compactMap(\.tabBarItem), into: &items)
        // Only collect `container.tabBar.items` on legacy `viewControllers`-backed bars: on iOS 18+
        // `UITab`-backed bars, `container.tabBar.items` are UIKit's `UITab`-owned synthetic items,
        // and strongly retaining them across `detachBuiltTabsForHandoff` pins every `UITab` alive.
        var hasModernTabs = false
        if #available(iOS 18.0, tvOS 18.0, *) { hasModernTabs = !container.tabs.isEmpty }
        if !hasModernTabs, let barItems = container.tabBar.items { mergeTabBarItems(barItems, into: &items) }
        return items
    }

    static func mergeTabBarItems(_ additions: [UITabBarItem], into items: inout [UITabBarItem]) {
        var seen = Set(items.map(ObjectIdentifier.init))
        for item in additions where seen.insert(ObjectIdentifier(item)).inserted {
            items.append(item)
        }
    }

    /// Rebind `items` onto a fresh plain `UITabBar` before running `body` so any dangling unowned
    /// bar reference left by a deallocated bar is replaced before UIKit reads `tabBarItem`.
    /// Measured on iOS 27.2 with `MallocScribble=1`: without rebinding first, `setTabs`,
    /// `setViewControllers`, or later writes trap in `swift_abortRetainUnowned`.
    static func withReboundTabBarItems(_ items: [UITabBarItem], _ body: () -> Void) {
        rebindRetiredTabBarItems(items)
        body()
    }

    /// Rebind `items` onto a fresh plain empty offscreen `UITabBar` and anchor that empty bar to
    /// `items` so externally still-live items remain crash-free without creating a retain cycle.
    static func rebindRetiredTabBarItems(_ items: [UITabBarItem]) {
        var unique: [UITabBarItem] = []
        mergeTabBarItems(items, into: &unique)
        guard !unique.isEmpty else { return }
        autoreleasepool {
            let rebind = UITabBar()
            rebind.items = unique
            rebind.layoutIfNeeded()
            rebind.selectedItem = nil
            rebind.setItems(nil, animated: false)
            rebind.setNeedsLayout()
            rebind.layoutIfNeeded()
            for item in unique {
                if let existing = objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarBox {
                    existing.bar = rebind
                } else {
                    objc_setAssociatedObject(item, &retiredTabBarsKey, RetiredTabBarBox(rebind), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
                }
            }
        }
    }

    private static func isModernUITabBarController(_ tbc: UITabBarController) -> Bool {
        if #available(iOS 18.0, tvOS 18.0, *) { return !tbc.tabs.isEmpty }
        return false
    }

    /// Discover `UITabBar`s strictly inside `owner`'s own controller/view hierarchy (bounded
    /// to 256 views so wide/deep subtrees never pay unbounded traversal costs and unrelated
    /// scenes or windows are never touched).
    private static func discoveredTabBars(in owner: UIViewController, stacks: [UIViewController] = []) -> [UITabBar] {
        var controllers: [UIViewController] = []
        var seenControllers = Set<ObjectIdentifier>()
        var pending: [UIViewController] = [owner]
        for stack in stacks {
            if let tbc = stack.tabBarController { pending.append(tbc) }
            if #available(iOS 18.0, tvOS 18.0, *), let tbc = stack.tab?.tabBarController {
                pending.append(tbc)
            }
        }
        while let vc = pending.popLast() {
            guard seenControllers.insert(ObjectIdentifier(vc)).inserted else { continue }
            controllers.append(vc)
            pending += vc.children
        }
        var bars: [UITabBar] = []
        var seenBars = Set<ObjectIdentifier>()
        for vc in controllers {
            guard let tbc = vc as? UITabBarController else { continue }
            let bar = tbc.tabBar
            if seenBars.insert(ObjectIdentifier(bar)).inserted { bars.append(bar) }
        }
        var visitedViews = Set<ObjectIdentifier>()
        var visits = 0
        let visitBudget = 256
        for vc in controllers.reversed() {
            guard let rootView = vc.viewIfLoaded, visits < visitBudget else { continue }
            var views: [(UIView, Int)] = [(rootView, 0)]
            while let (view, depth) = views.popLast(), visits < visitBudget {
                guard visitedViews.insert(ObjectIdentifier(view)).inserted else { continue }
                visits += 1
                if let bar = view as? UITabBar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                    bars.append(bar)
                }
                guard depth < 24 else { continue }
                for child in view.subviews { views.append((child, depth + 1)) }
            }
        }
        return bars
    }

    /// `UITabBarItem` identities actively owned by a `UITabBarController.tabBar` inside `owner`.
    /// Includes `tbc.tabBar.items` for both legacy and `UITab`-backed controllers, plus legacy
    /// `viewControllers`' items, so live adopted items are never stolen onto an offscreen anchor.
    static func adoptedTabBarControllerItemIDs(in owner: UIViewController,
                                               stacks: [UIViewController] = []) -> Set<ObjectIdentifier> {
        var ids = Set<ObjectIdentifier>()
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            guard let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar else { continue }
            for item in bar.items ?? [] { ids.insert(ObjectIdentifier(item)) }
            if !isModernUITabBarController(tbc) {
                for vc in tbc.viewControllers ?? [] {
                    if let item = vc.tabBarItem { ids.insert(ObjectIdentifier(item)) }
                }
            }
        }
        return ids
    }

    fileprivate static func ownedBarItemIDs(in owner: UIViewController,
                                            excludingBarID: ObjectIdentifier? = nil) -> Set<ObjectIdentifier> {
        var ids = Set<ObjectIdentifier>()
        for bar in discoveredTabBars(in: owner) where ObjectIdentifier(bar) != excludingBarID {
            if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar {
                for item in bar.items ?? [] { ids.insert(ObjectIdentifier(item)) }
                for vc in tbc.viewControllers ?? [] {
                    if let item = vc.tabBarItem { ids.insert(ObjectIdentifier(item)) }
                }
                #if os(iOS)
                if (tbc.viewControllers?.count ?? 0) > 5, let moreItem = tbc.moreNavigationController.tabBarItem {
                    ids.insert(ObjectIdentifier(moreItem))
                }
                #endif
            } else {
                for item in bar.items ?? [] { ids.insert(ObjectIdentifier(item)) }
            }
        }
        return ids
    }

    /// Protect `items` against a retiring `UITabBar` deallocating before `items` do by
    /// associating a non-retaining deallocation guard directly on the bar.
    static func protectTabBarItems(_ items: [UITabBarItem], of controller: UITabBarController,
                                   owner: UIViewController? = nil) {
        protectTabBarItems(items, bar: controller.tabBar, owner: owner)
    }

    static func protectTabBarItems(_ items: [UITabBarItem], bar: UITabBar, owner: UIViewController? = nil) {
        guard !items.isEmpty else { return }
        if let existing = objc_getAssociatedObject(bar, &retiredTabBarGuardKey) as? RetiredTabBarDeallocGuard {
            existing.merge(items, owner: owner)
        } else {
            let guardObj = RetiredTabBarDeallocGuard(items: items, bar: bar, owner: owner)
            objc_setAssociatedObject(bar, &retiredTabBarGuardKey, guardObj, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }

    /// Guard standalone `UITabBar` subviews already loaded inside `owner` so removing and freeing
    /// them (for example in `didMove(toParent:)` or on handoff abort) immediately rebinds their items.
    static func protectOwnedStandaloneTabBars(in owner: UIViewController, stacks: [UIViewController] = [],
                                              extraItems: [UITabBarItem] = []) {
        var targetIDs = Set(stacks.compactMap(\.tabBarItem).map(ObjectIdentifier.init))
        for item in extraItems { targetIDs.insert(ObjectIdentifier(item)) }
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            guard !(bar.delegate is UITabBarController), let barItems = bar.items, !barItems.isEmpty else { continue }
            let hitItems = targetIDs.isEmpty ? barItems : barItems.filter { targetIDs.contains(ObjectIdentifier($0)) }
            if !hitItems.isEmpty {
                protectTabBarItems(hitItems, bar: bar, owner: owner)
            }
        }
    }

    /// Clear `bar`'s deallocation guard once `bar` has already been emptied and every item has
    /// been reclaimed or rebound off `bar`.
    static func disarmRetiredTabBarGuard(on bar: UITabBar) {
        if let existing = objc_getAssociatedObject(bar, &retiredTabBarGuardKey) as? RetiredTabBarDeallocGuard {
            existing.items = []
        }
        objc_setAssociatedObject(bar, &retiredTabBarGuardKey, nil, .OBJC_ASSOCIATION_ASSIGN)
    }

    /// Refresh standalone `UITabBar` subviews strictly inside `owner` that display any of `items`,
    /// keeping live `title`/`badgeValue`/`image` edits rendered and guarding those bars on dealloc
    /// without KVO or cross-scene scans.
    static func refreshOwnedStandaloneTabBars(in owner: UIViewController, items: [UITabBarItem],
                                              stacks: [UIViewController] = [],
                                              excludingBarID: ObjectIdentifier? = nil) {
        guard !items.isEmpty else { return }
        let targetIDs = Set(items.map(ObjectIdentifier.init))
        for bar in discoveredTabBars(in: owner, stacks: stacks) where ObjectIdentifier(bar) != excludingBarID {
            guard !(bar.delegate is UITabBarController),
                  let savedItems = bar.items, !savedItems.isEmpty,
                  savedItems.contains(where: { targetIDs.contains(ObjectIdentifier($0)) }) else { continue }
            let hitItems = savedItems.filter { targetIDs.contains(ObjectIdentifier($0)) }
            protectTabBarItems(hitItems, bar: bar, owner: owner)
            withReboundTabBarItems(hitItems) {
                UIView.performWithoutAnimation {
                    let savedSelected = bar.selectedItem
                    bar.setItems(nil, animated: false)
                    bar.setNeedsLayout()
                    bar.layoutIfNeeded()
                    guard (bar.items ?? []).isEmpty else { return }
                    bar.setItems(savedItems, animated: false)
                    if bar.selectedItem == nil,
                       let current = bar.items,
                       current.count == savedItems.count,
                       zip(current, savedItems).allSatisfy({ $0 === $1 }) {
                        bar.selectedItem = savedSelected
                    }
                    bar.setNeedsLayout()
                    bar.layoutIfNeeded()
                }
            }
        }
    }

    /// Reconcile `items` strictly within the accepted `owned` container: reclaims newly loaded legacy
    /// `UITabBarController` stacks (skipping bars already rebound in `excludingBarIDs`), refreshes and
    /// guards standalone `UITabBar`s inside `owned`, and rebinds any unadopted items (including `UITab`
    /// stack items whose `tbc.tabBar.items` are UIKit-synthetic) onto an offscreen anchor.
    @discardableResult
    static func reconcileAcceptedHandoffItems(_ items: [UITabBarItem], in owned: UIViewController,
                                              stacks: [UIViewController] = [],
                                              excludingBarIDs: Set<ObjectIdentifier> = []) -> Set<ObjectIdentifier> {
        var reconciledBarIDs = excludingBarIDs
        var all = items
        mergeTabBarItems(stacks.compactMap(\.tabBarItem), into: &all)
        guard !all.isEmpty else { return reconciledBarIDs }
        var adoptedIDs = adoptedTabBarControllerItemIDs(in: owned, stacks: stacks)
        let bars = discoveredTabBars(in: owned, stacks: stacks)
        let stackIDs = Set(stacks.map(ObjectIdentifier.init))
        for bar in bars {
            let barID = ObjectIdentifier(bar)
            if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar {
                guard !reconciledBarIDs.contains(barID) else { continue }
                let matchingStacks: [UIViewController]
                if !isModernUITabBarController(tbc) {
                    matchingStacks = (tbc.viewControllers ?? []).filter { stackIDs.contains(ObjectIdentifier($0)) }
                } else {
                    let barItemIDs = Set((bar.items ?? []).map(ObjectIdentifier.init))
                    matchingStacks = stacks.filter { stack in
                        stack.tabBarItem.map { barItemIDs.contains(ObjectIdentifier($0)) } == true
                    }
                }
                if !matchingStacks.isEmpty {
                    reclaimTabBarItems(matchingStacks, in: tbc)
                    reconciledBarIDs.insert(barID)
                }
                continue
            }
            for item in bar.items ?? [] { adoptedIDs.insert(ObjectIdentifier(item)) }
        }
        refreshOwnedStandaloneTabBars(in: owned, items: all, stacks: stacks)
        let unadopted = all.filter { !adoptedIDs.contains(ObjectIdentifier($0)) }
        rebindRetiredTabBarItems(unadopted)
        return reconciledBarIDs
    }

    /// Rebind legacy `UITabBarController`s strictly inside `owned` that adopted any of `stacks`
    /// while Exact's retiring legacy container was still populated, without KVO or cross-scene scans.
    func rebindAdoptedTabBarControllers(in owned: UIViewController, owning stacks: [UIViewController],
                                        excluding retiring: UITabBarController, term: Int) -> Set<ObjectIdentifier> {
        let stackIDs = Set(stacks.map(ObjectIdentifier.init))
        guard !stackIDs.isEmpty else { return [] }
        var controllers: [UITabBarController] = []
        var seen = Set<ObjectIdentifier>([ObjectIdentifier(retiring)])
        var pending: [UIViewController] = [owned]
        for stack in stacks {
            if let tbc = stack.tabBarController { pending.append(tbc) }
        }
        while let vc = pending.popLast() {
            guard seen.insert(ObjectIdentifier(vc)).inserted else { continue }
            if let tbc = vc as? UITabBarController, !Self.isModernUITabBarController(tbc),
               let vcs = tbc.viewControllers, vcs.contains(where: { stackIDs.contains(ObjectIdentifier($0)) }) {
                controllers.append(tbc)
            }
            pending += vc.children
        }
        var reboundBarIDs = Set<ObjectIdentifier>()
        for tbc in controllers {
            guard tabOwner === owned, tabOwnerTerm == term, presenter.session != nil else { break }
            guard let savedVCs = tbc.viewControllers, !savedVCs.isEmpty,
                  savedVCs.contains(where: { stackIDs.contains(ObjectIdentifier($0)) }) else { continue }
            let savedSelected = tbc.selectedViewController
            #if os(iOS)
            let savedCustom = tbc.customizableViewControllers
            let hadMore = savedVCs.count > 5
            let selectedMore = hadMore && savedSelected === tbc.moreNavigationController
            let savedMoreItem = hadMore ? tbc.moreNavigationController.tabBarItem : nil
            #endif
            var items = savedVCs.compactMap(\.tabBarItem)
            if let barItems = tbc.tabBar.items { Self.mergeTabBarItems(barItems, into: &items) }
            reboundBarIDs.insert(ObjectIdentifier(tbc.tabBar))
            Self.withReboundTabBarItems(items) {
                UIView.performWithoutAnimation {
                    let placeholder = UIViewController()
                    tbc.setViewControllers([placeholder], animated: false)
                    // Always recover `tbc` if it still holds our temporary placeholder (even if a callback
                    // retired Exact's term without installing replacement controllers).
                    guard tbc.viewControllers?.count == 1, tbc.viewControllers?.first === placeholder else { return }
                    tbc.setViewControllers(savedVCs, animated: false)
                    guard tabOwner === owned, tabOwnerTerm == term, presenter.session != nil,
                          let currentVCs = tbc.viewControllers,
                          currentVCs.elementsEqual(savedVCs, by: ===) else { return }
                    #if os(iOS)
                    if let currentCustom = tbc.customizableViewControllers,
                       currentCustom.elementsEqual(savedVCs, by: ===) {
                        if let savedCustom, !savedCustom.elementsEqual(savedVCs, by: ===) {
                            tbc.customizableViewControllers = savedCustom
                        } else if savedCustom == nil {
                            tbc.customizableViewControllers = nil
                        }
                    }
                    if let savedMoreItem,
                       let postMoreItem = tbc.moreNavigationController.tabBarItem,
                       postMoreItem !== savedMoreItem,
                       postMoreItem.badgeValue == nil,
                       postMoreItem.tag == 0,
                       postMoreItem.title == nil || postMoreItem.title == "More" {
                        tbc.moreNavigationController.tabBarItem = savedMoreItem
                    }
                    if tbc.selectedViewController == nil || tbc.selectedViewController === savedVCs.first {
                        if selectedMore {
                            tbc.selectedViewController = tbc.moreNavigationController
                        } else if let sel = savedSelected, tbc.selectedViewController !== sel,
                                  savedVCs.contains(where: { $0 === sel }) {
                            tbc.selectedViewController = sel
                        }
                    }
                    #else
                    if let sel = savedSelected, tbc.selectedViewController !== sel,
                       tbc.selectedViewController == nil || tbc.selectedViewController === savedVCs.first,
                       savedVCs.contains(where: { $0 === sel }) {
                        tbc.selectedViewController = sel
                    }
                    #endif
                    tbc.tabBar.setNeedsLayout()
                    tbc.tabBar.layoutIfNeeded()
                }
            }
        }
        return reboundBarIDs
    }

    /// Reclaim `navs`'s `tabBarItem`s back into Exact's own `container.tabBar` without calling
    /// `setViewControllers`, repairing any dangling bar reference from a declined offer.
    static func reclaimTabBarItems(_ navs: [UIViewController], in container: UITabBarController) {
        let items = navs.compactMap(\.tabBarItem)
        guard !items.isEmpty else { return }
        withReboundTabBarItems(items) {
            UIView.performWithoutAnimation {
                let saved = navs.map(\.tabBarItem)
                var swapped: [(nav: UIViewController, placeholder: UITabBarItem, saved: UITabBarItem?)] = []
                for (nav, original) in zip(navs, saved) {
                    guard nav.tabBarItem === original else { continue }
                    let placeholder = UITabBarItem()
                    nav.tabBarItem = placeholder
                    swapped.append((nav, placeholder, original))
                }
                guard !swapped.isEmpty else { return }
                container.tabBar.setNeedsLayout()
                container.tabBar.layoutIfNeeded()
                for entry in swapped where entry.nav.tabBarItem === entry.placeholder {
                    entry.nav.tabBarItem = entry.saved
                }
                container.tabBar.setNeedsLayout()
                container.tabBar.layoutIfNeeded()
            }
        }
    }

    #if os(iOS)
    static func reclaimMoreTabBarItem(in container: UITabBarController) {
        guard (container.viewControllers?.count ?? 0) > 5,
              let savedMore = container.moreNavigationController.tabBarItem else { return }
        withReboundTabBarItems([savedMore]) {
            UIView.performWithoutAnimation {
                let placeholder = UITabBarItem(tabBarSystemItem: .more, tag: savedMore.tag)
                container.moreNavigationController.tabBarItem = placeholder
                container.tabBar.setNeedsLayout()
                container.tabBar.layoutIfNeeded()
                if container.moreNavigationController.tabBarItem === placeholder {
                    container.moreNavigationController.tabBarItem = savedMore
                    container.tabBar.setNeedsLayout()
                    container.tabBar.layoutIfNeeded()
                }
            }
        }
    }
    #endif

    static func observeExplicitResign(of responder: UIResponder?, selected: UIViewController?,
                                      in container: TabController?, during body: () -> Void) -> Bool {
        guard let responder, responderWindow(responder) != nil else {
            body()
            return false
        }
        #if os(iOS)
        var tabControllerExplicitQuery = false
        var nodeAncestorExplicitQuery = false
        var involuntaryRebase = false
        var leavingWindow = false
        func isStillOwnedByContainer() -> Bool {
            guard let container, let containerView = container.viewIfLoaded else { return false }
            let inView = responderIsDescendant(responder, of: containerView)
            let inParent = selected.map { $0.parent === container } ?? true
            return inView && inParent
        }
        var mounts: [(mount: PresentationMount, prev: (() -> Void)?)] = []
        func collectMounts(from vc: UIViewController?) {
            guard let vc else { return }
            if let mount = vc.viewIfLoaded as? PresentationMount {
                let prev = mount.willLeaveWindow
                mounts.append((mount, prev))
                mount.willLeaveWindow = {
                    leavingWindow = true
                    prev?()
                }
                return
            }
            if let nav = vc as? UINavigationController {
                collectMounts(from: nav.topViewController)
            } else if let split = vc as? UISplitViewController {
                for col in split.viewControllers { collectMounts(from: col) }
            } else if let plain = vc as? PlainTab {
                collectMounts(from: plain.route)
            } else {
                for child in vc.children { collectMounts(from: child) }
            }
        }
        collectMounts(from: selected)
        let prevHook = container?.onFirstResponderRebaseQuery
        let prevNodeHook = NodeView.onFirstResponderRebaseQuery
        container?.onFirstResponderRebaseQuery = { [weak responder] in
            if !leavingWindow && responder?.isFirstResponder == true && isStillOwnedByContainer() {
                if !involuntaryRebase { tabControllerExplicitQuery = true }
            } else if !nodeAncestorExplicitQuery {
                involuntaryRebase = true
            }
            prevHook?()
        }
        NodeView.onFirstResponderRebaseQuery = { [weak responder] queried in
            if let responder, queried !== responder, responderIsDescendant(responder, of: queried) {
                if !leavingWindow && responder.isFirstResponder && isStillOwnedByContainer() {
                    if !involuntaryRebase { nodeAncestorExplicitQuery = true }
                } else if !nodeAncestorExplicitQuery {
                    involuntaryRebase = true
                }
            }
            prevNodeHook?(queried)
        }
        defer {
            container?.onFirstResponderRebaseQuery = prevHook
            NodeView.onFirstResponderRebaseQuery = prevNodeHook
            for entry in mounts.reversed() { entry.mount.willLeaveWindow = entry.prev }
        }
        body()
        if responder.isFirstResponder { return false }
        if (tabControllerExplicitQuery || nodeAncestorExplicitQuery) && !involuntaryRebase { return true }
        return !leavingWindow && !involuntaryRebase && isStillOwnedByContainer()
        #else
        body()
        return false
        #endif
    }
}
#endif
