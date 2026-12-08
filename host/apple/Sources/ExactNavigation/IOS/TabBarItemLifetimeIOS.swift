// Protects retained `UITabBarItem`s across `UITabBarController` and standalone
// `UITabBar` teardown so later `title`/`badgeValue` writes never hit UIKit's
// dangling unowned bar reference (`swift_abortRetainUnowned` on iOS 27.2).
#if os(iOS) || os(tvOS)
import ObjectiveC
import UIKit

private final class WeakTabBarItemBox {
    weak var item: UITabBarItem?
    init(_ item: UITabBarItem) { self.item = item }
}

private final class WeakTabBarBox {
    weak var bar: UITabBar?
    init(_ bar: UITabBar) { self.bar = bar }
}

private final class CandidateTabBarsBox {
    var bars: [WeakTabBarBox] = []
}

private final class RetiredTabBarBox {
    var bar: UITabBar
    init(_ bar: UITabBar) { self.bar = bar }
}

/// Associated directly onto a `UITabBar` without retaining it so the bar's items, selection,
/// and lifetime are never disturbed while the bar lives. Once the bar itself deallocates
/// (after `UITabBar.dealloc` and any subclass `deinit` release their references), any
/// externally still-live `UITabBarItem`s are reclaimed into surviving live bars or rebound
/// onto a fresh plain empty `UITabBar`.
private final class RetiredTabBarDeallocGuard {
    let barID: ObjectIdentifier
    var items: [WeakTabBarItemBox]

    init(bar: UITabBar, items: [UITabBarItem]) {
        self.barID = ObjectIdentifier(bar)
        self.items = items.map(WeakTabBarItemBox.init)
    }

    func merge(_ additions: [UITabBarItem]) {
        items.removeAll { $0.item == nil }
        var seen = Set(items.compactMap(\.item).map(ObjectIdentifier.init))
        for item in additions where seen.insert(ObjectIdentifier(item)).inserted {
            items.append(WeakTabBarItemBox(item))
        }
    }

    deinit {
        let live = items.compactMap(\.item)
        let dyingID = barID
        guard !live.isEmpty else { return }
        // Runs synchronously on the main thread when a bar deallocates so immediate subsequent
        // `title`/`badgeValue` edits never dereference the freed bar; off-main dealloc defers to main.
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                NavigationHost.reconcileRetiredTabBarItems(live, excluding: dyingID)
            }
        } else {
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    NavigationHost.reconcileRetiredTabBarItems(live, excluding: nil)
                }
            }
        }
    }
}

private nonisolated(unsafe) var retiredTabBarsKey: UInt8 = 0
private nonisolated(unsafe) var retiredTabBarGuardKey: UInt8 = 0
private nonisolated(unsafe) var candidateTabBarsKey: UInt8 = 0

extension NavigationHost {
    static func collectTabBarItems(_ navs: [UIViewController], in container: UITabBarController) -> [UITabBarItem] {
        var items: [UITabBarItem] = []
        mergeTabBarItems(navs.compactMap(\.tabBarItem), into: &items)
        if let barItems = container.tabBar.items { mergeTabBarItems(barItems, into: &items) }
        return items
    }

    static func mergeTabBarItems(_ additions: [UITabBarItem], into items: inout [UITabBarItem]) {
        var seen = Set(items.map(ObjectIdentifier.init))
        for item in additions where seen.insert(ObjectIdentifier(item)).inserted {
            items.append(item)
        }
    }

    /// Rebind `items` onto a fresh plain `UITabBar` before running `body` so any dangling unowned
    /// bar reference left by a deallocated scratch `UITabBarController` or `UITabBar` during a
    /// declined `tabContainer` call is replaced before UIKit reads `tabBarItem`. Measured on
    /// iOS 27.2 with `MallocScribble=1`: without rebinding first, `container.setTabs` or later writes
    /// trap in `swift_abortRetainUnowned`. Remove once Apple fixes `UITabBarItem`'s unowned bar reference.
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
        let rebind = UITabBar()
        rebind.items = unique
        rebind.layoutIfNeeded()
        rebind.selectedItem = nil
        rebind.setItems(nil, animated: false)
        rebind.setNeedsLayout()
        rebind.layoutIfNeeded()
        for item in unique {
            if let box = objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarBox {
                box.bar = rebind
            } else {
                objc_setAssociatedObject(item, &retiredTabBarsKey, RetiredTabBarBox(rebind), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            }
        }
    }

    /// Track `bar` weakly on each `item` so if a sibling guarded bar later deallocates while `bar`
    /// is still alive (even offscreen or without a `UIWindowScene`), `reconcileRetiredTabBarItems`
    /// keeps `item` bound to `bar`.
    static func recordCandidateTabBar(_ bar: UITabBar, for items: [UITabBarItem]) {
        for item in items {
            let box = (objc_getAssociatedObject(item, &candidateTabBarsKey) as? CandidateTabBarsBox) ?? {
                let made = CandidateTabBarsBox()
                objc_setAssociatedObject(item, &candidateTabBarsKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
                return made
            }()
            box.bars.removeAll { $0.bar == nil }
            if !box.bars.contains(where: { $0.bar === bar }) {
                box.bars.append(WeakTabBarBox(bar))
            }
        }
    }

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
        for vc in controllers.reversed() {
            guard let rootView = vc.viewIfLoaded else { continue }
            var views = [rootView]
            while let view = views.popLast() {
                guard visitedViews.insert(ObjectIdentifier(view)).inserted else { continue }
                if let bar = view as? UITabBar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                    bars.append(bar)
                }
                views += view.subviews
            }
        }
        return bars
    }

    /// Guard every `UITabBar` currently held by `owner` (or any `UITabBarController` adopting
    /// `stacks`) for ONLY the items that bar displays, without retaining or mutating the bar.
    static func protectDisplayedTabBars(in owner: UIViewController, stacks: [UIViewController] = []) {
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            var barItems = bar.items ?? []
            if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar {
                mergeTabBarItems((tbc.viewControllers ?? []).compactMap(\.tabBarItem), into: &barItems)
            }
            if !barItems.isEmpty { protectTabBarItems(barItems, bar: bar) }
        }
    }

    private static func isEffectivelyVisible(_ bar: UITabBar) -> Bool {
        guard let window = bar.window, !window.isHidden, window.alpha > 0.01 else { return false }
        var current: UIView? = bar
        while let view = current {
            if view.isHidden || view.alpha <= 0.01 { return false }
            if view === window { return true }
            current = view.superview
        }
        return false
    }

    /// Reconcile still-live `items` after a guarded `UITabBar` (`excluding`) deallocates or an
    /// offer aborts/declines: candidate bars run in ascending visibility priority (offscreen first,
    /// hidden window bars second, effectively visible onscreen bars third, and `preferredBar` last
    /// when supplied) so the highest-priority surviving owner always wins any shared or collateral
    /// item; unreclaimed target items are rebound onto a fresh plain empty bar.
    static func reconcileRetiredTabBarItems(_ items: [UITabBarItem], excluding dyingBarID: ObjectIdentifier? = nil,
                                            preferredBar: UITabBar? = nil, rebindUnreclaimed: Bool = true) {
        var unique: [UITabBarItem] = []
        mergeTabBarItems(items, into: &unique)
        guard !unique.isEmpty else { return }
        let targetIDs = Set(unique.map(ObjectIdentifier.init))
        var reclaimIDs = targetIDs
        var offscreenCandidates: [UITabBar] = []
        var hiddenWindowCandidates: [UITabBar] = []
        var visibleCandidates: [UITabBar] = []
        var seenBars = Set<ObjectIdentifier>()
        if let dyingBarID { seenBars.insert(dyingBarID) }
        let preferredID = preferredBar.map(ObjectIdentifier.init)
        if let preferredID { seenBars.insert(preferredID) }
        func classify(_ bar: UITabBar) {
            guard seenBars.insert(ObjectIdentifier(bar)).inserted else { return }
            if bar.window == nil {
                offscreenCandidates.append(bar)
            } else if isEffectivelyVisible(bar) {
                visibleCandidates.append(bar)
            } else {
                hiddenWindowCandidates.append(bar)
            }
        }
        for scene in UIApplication.shared.connectedScenes {
            guard let windowScene = scene as? UIWindowScene else { continue }
            for window in windowScene.windows {
                var views: [UIView] = [window]
                while let view = views.popLast() {
                    if let bar = view as? UITabBar { classify(bar) }
                    views += view.subviews
                }
            }
        }
        for item in unique {
            guard let box = objc_getAssociatedObject(item, &candidateTabBarsKey) as? CandidateTabBarsBox else { continue }
            box.bars.removeAll { $0.bar == nil }
            for entry in box.bars {
                if let bar = entry.bar { classify(bar) }
            }
        }
        var candidates = offscreenCandidates + hiddenWindowCandidates + visibleCandidates
        if let preferredBar, dyingBarID != preferredID {
            candidates.append(preferredBar)
        }
        var reclaimed = Set<ObjectIdentifier>()
        for bar in candidates {
            guard let barItems = bar.items, !barItems.isEmpty else { continue }
            let hitItems = barItems.filter { reclaimIDs.contains(ObjectIdentifier($0)) }
            guard !hitItems.isEmpty else { continue }
            if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar {
                var hasModernTabs = false
                if #available(iOS 18.0, tvOS 18.0, *) { hasModernTabs = !tbc.tabs.isEmpty }
                if hasModernTabs {
                    if #available(iOS 18.0, tvOS 18.0, *) {
                        let savedResponder = findFirstResponderInScene(of: tbc.viewIfLoaded?.window)
                        let cycle = {
                            withReboundTabBarItems(hitItems) {
                                UIView.performWithoutAnimation {
                                    let savedTabs = tbc.tabs
                                    let savedSelectedTab = tbc.selectedTab
                                    tbc.setTabs([], animated: false)
                                    guard tbc.tabs.isEmpty else { return }
                                    tbc.setTabs(savedTabs, animated: false)
                                    if tbc.tabs.count == savedTabs.count,
                                       zip(tbc.tabs, savedTabs).allSatisfy({ $0 === $1 }),
                                       let savedSelectedTab, savedTabs.contains(where: { $0 === savedSelectedTab }) {
                                        tbc.selectedTab = savedSelectedTab
                                    }
                                    tbc.tabBar.layoutIfNeeded()
                                }
                            }
                        }
                        if let exactTabs = tbc as? TabController, let host = exactTabs.host {
                            host.withMutedTabProxy(cycle)
                        } else {
                            cycle()
                        }
                        if let responder = savedResponder, !responder.isFirstResponder,
                           responder.window != nil, responder.canBecomeFirstResponder {
                            responder.becomeFirstResponder()
                        }
                        let finalItems = bar.items ?? []
                        let finalIDs = Set(finalItems.map(ObjectIdentifier.init))
                        for item in hitItems where finalIDs.contains(ObjectIdentifier(item)) {
                            reclaimed.insert(ObjectIdentifier(item))
                        }
                        for item in finalItems { reclaimIDs.insert(ObjectIdentifier(item)) }
                        if !finalItems.isEmpty { protectTabBarItems(finalItems, bar: bar) }
                    }
                } else {
                    let hitIDs = Set(hitItems.map(ObjectIdentifier.init))
                    let matching = (tbc.viewControllers ?? []).filter { vc in
                        vc.tabBarItem.map { hitIDs.contains(ObjectIdentifier($0)) } == true
                    }
                    if !matching.isEmpty {
                        reclaimTabBarItems(matching, in: tbc)
                        let liveItems = (tbc.viewControllers ?? []).compactMap(\.tabBarItem)
                        let liveIDs = Set(liveItems.map(ObjectIdentifier.init))
                        for item in hitItems where liveIDs.contains(ObjectIdentifier(item)) {
                            reclaimed.insert(ObjectIdentifier(item))
                        }
                        if !liveItems.isEmpty { protectTabBarItems(liveItems, bar: bar) }
                    }
                    #if os(iOS)
                    if (tbc.viewControllers?.count ?? 0) > 5,
                       let moreItem = tbc.moreNavigationController.tabBarItem,
                       hitIDs.contains(ObjectIdentifier(moreItem)) {
                        reclaimMoreTabBarItem(in: tbc)
                        if (tbc.viewControllers?.count ?? 0) > 5,
                           let currentMore = tbc.moreNavigationController.tabBarItem {
                            if currentMore === moreItem {
                                reclaimed.insert(ObjectIdentifier(moreItem))
                            }
                            protectTabBarItems([currentMore], bar: bar)
                        }
                    }
                    #endif
                }
            } else {
                let savedItems = bar.items ?? []
                withReboundTabBarItems(hitItems) {
                    UIView.performWithoutAnimation {
                        let savedSelected = bar.selectedItem
                        bar.setItems(nil, animated: false)
                        bar.layoutIfNeeded()
                        guard (bar.items ?? []).isEmpty else { return }
                        bar.setItems(savedItems, animated: false)
                        if let current = bar.items,
                           current.count == savedItems.count,
                           zip(current, savedItems).allSatisfy({ $0 === $1 }) {
                            bar.selectedItem = savedSelected
                        }
                        bar.layoutIfNeeded()
                    }
                }
                let finalItems = bar.items ?? []
                let finalIDs = Set(finalItems.map(ObjectIdentifier.init))
                for item in hitItems where finalIDs.contains(ObjectIdentifier(item)) {
                    reclaimed.insert(ObjectIdentifier(item))
                }
                for item in finalItems { reclaimIDs.insert(ObjectIdentifier(item)) }
                if !finalItems.isEmpty { protectTabBarItems(finalItems, bar: bar) }
            }
        }
        if rebindUnreclaimed {
            let unreclaimed = unique.filter { !reclaimed.contains(ObjectIdentifier($0)) }
            rebindRetiredTabBarItems(unreclaimed)
        }
    }

    /// Reclaim `navs`'s `tabBarItem`s back into `container.tabBar` without calling `setViewControllers`
    /// (zero window leaves, preserving item identity and live updates) after a declined offer that may
    /// have laid out an item in a temporary standalone `UITabBar` that has since deallocated.
    static func reclaimTabBarItems(_ navs: [UIViewController], in container: UITabBarController) {
        let items = navs.compactMap(\.tabBarItem)
        guard !items.isEmpty else { return }
        withReboundTabBarItems(items) {
            UIView.performWithoutAnimation {
                let saved = navs.map(\.tabBarItem)
                let placeholders = navs.map { _ in UITabBarItem() }
                for (nav, placeholder) in zip(navs, placeholders) { nav.tabBarItem = placeholder }
                container.tabBar.setNeedsLayout()
                container.tabBar.layoutIfNeeded()
                for (nav, (placeholder, item)) in zip(navs, zip(placeholders, saved)) {
                    if nav.tabBarItem === placeholder { nav.tabBarItem = item }
                }
                container.tabBar.setNeedsLayout()
                container.tabBar.layoutIfNeeded()
            }
        }
    }

    #if os(iOS)
    /// Reclaim UIKit's `moreNavigationController.tabBarItem` back into `container.tabBar` while
    /// preserving object identity and live badge updates with zero `setViewControllers` leaves.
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

    /// Protect `items` against `bar` deallocating before `items` do by associating a non-retaining
    /// deallocation guard directly on `bar`. Never strongly anchors a scene-backed `UITabBar` onto
    /// `items` so UIKit's visual provider cannot form a `UITabBar <-> UITabBarItem` retain cycle.
    static func protectTabBarItems(_ items: [UITabBarItem], of controller: UITabBarController) {
        protectTabBarItems(items, bar: controller.tabBar)
    }

    static func protectTabBarItems(_ items: [UITabBarItem], bar: UITabBar) {
        guard !items.isEmpty else { return }
        recordCandidateTabBar(bar, for: items)
        if let existing = objc_getAssociatedObject(bar, &retiredTabBarGuardKey) as? RetiredTabBarDeallocGuard {
            existing.merge(items)
        } else {
            let guardObj = RetiredTabBarDeallocGuard(bar: bar, items: items)
            objc_setAssociatedObject(bar, &retiredTabBarGuardKey, guardObj, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }

    /// Protect `items` across every `UITabBarController` and standalone `UITabBar` subview
    /// in `owner`'s controller and view hierarchy, plus any `UITabBarController` already
    /// adopting `stacks` inside an unloaded wrapper whose `children` are not yet populated.
    static func protectTabBarItems(_ items: [UITabBarItem], in owner: UIViewController, stacks: [UIViewController] = []) {
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            var all = items
            if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
            protectTabBarItems(all, bar: bar)
        }
    }
}
#endif
