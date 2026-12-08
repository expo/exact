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

private final class RetiredTabBarsBox {
    var bars: [UITabBar] = []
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
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                NavigationHost.reconcileRetiredTabBarItems(live, excluding: dyingID)
            }
        } else {
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    NavigationHost.reconcileRetiredTabBarItems(live, excluding: dyingID)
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

    static func clearDetachedTabBar(_ bar: UITabBar) {
        guard !(bar.delegate is UITabBarController), bar.window == nil else { return }
        if bar.selectedItem != nil { bar.selectedItem = nil }
        if bar.items?.isEmpty == false { bar.setItems(nil, animated: false) }
        bar.setNeedsLayout()
        bar.layoutIfNeeded()
    }

    /// Anchor a detached `UITabBar` onto `items` so its lifetime matches theirs without retaining
    /// any `UITabBarController` or stack. Measured on iOS 27.2 with `MallocScribble=1`: UIKit's
    /// `UITabBarItem` keeps an internal unowned reference to the `UITabBar` that last laid it out
    /// even after `setViewControllers([])` or `setTabs([])`, crashing with `SIGABRT`
    /// (`swift_abortRetainUnowned` inside `-[UITabBarItem _updateViewAndPositionItems:]`) on later
    /// `title`/`badgeValue` writes if that `UITabBar` deallocates first. Clearing both `selectedItem`
    /// and `items` once detached breaks any retain cycle so both `item` and `bar` deallocate once
    /// unreferenced. Remove once Apple fixes `UITabBarItem` to clear or weaken its bar reference on detach.
    static func anchorRetiredTabBar(_ bar: UITabBar, to items: [UITabBarItem], replacing: Bool = false) {
        clearDetachedTabBar(bar)
        for item in items {
            let box = (objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarsBox) ?? {
                let made = RetiredTabBarsBox()
                objc_setAssociatedObject(item, &retiredTabBarsKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
                return made
            }()
            if replacing {
                box.bars = [bar]
            } else if !box.bars.contains(where: { $0 === bar }) {
                box.bars.append(bar)
            }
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

    /// Rebind `items` onto a fresh plain `UITabBar`, clear it, and anchor it to `items` so
    /// externally still-live items remain crash-free after their previous bar deallocates.
    static func rebindRetiredTabBarItems(_ items: [UITabBarItem]) {
        var unique: [UITabBarItem] = []
        mergeTabBarItems(items, into: &unique)
        guard !unique.isEmpty else { return }
        let rebind = UITabBar()
        rebind.items = unique
        rebind.layoutIfNeeded()
        anchorRetiredTabBar(rebind, to: unique, replacing: true)
    }

    /// Track `bar` weakly on each `item` so if a sibling guarded bar later deallocates while `bar`
    /// is still alive (even offscreen), `reconcileRetiredTabBarItems` keeps `item` bound to `bar`.
    private static func recordCandidateTabBar(_ bar: UITabBar, for items: [UITabBarItem]) {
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

    /// Reconcile still-live `items` after a guarded `UITabBar` (`excluding`) deallocates:
    /// any item currently held by a surviving live `UITabBar` (either a known offscreen/sibling bar
    /// or one mounted in an active window) is reclaimed onto that live bar without losing its items,
    /// selection, or live label updates; all remaining items are rebound onto a fresh plain empty bar.
    static func reconcileRetiredTabBarItems(_ items: [UITabBarItem], excluding dyingBarID: ObjectIdentifier) {
        var unique: [UITabBarItem] = []
        mergeTabBarItems(items, into: &unique)
        guard !unique.isEmpty else { return }
        let targetIDs = Set(unique.map(ObjectIdentifier.init))
        var candidates: [UITabBar] = []
        var seenBars = Set<ObjectIdentifier>([dyingBarID])
        for item in unique {
            guard let box = objc_getAssociatedObject(item, &candidateTabBarsKey) as? CandidateTabBarsBox else { continue }
            box.bars.removeAll { $0.bar == nil }
            for entry in box.bars {
                if let bar = entry.bar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                    candidates.append(bar)
                }
            }
        }
        for scene in UIApplication.shared.connectedScenes {
            guard let windowScene = scene as? UIWindowScene else { continue }
            for window in windowScene.windows {
                var views: [UIView] = [window]
                while let view = views.popLast() {
                    if let bar = view as? UITabBar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                        candidates.append(bar)
                    }
                    views += view.subviews
                }
            }
        }
        var reclaimed = Set<ObjectIdentifier>()
        for bar in candidates {
            guard let barItems = bar.items, !barItems.isEmpty else { continue }
            let hitItems = barItems.filter { targetIDs.contains(ObjectIdentifier($0)) }
            guard !hitItems.isEmpty else { continue }
            if let tbc = bar.delegate as? UITabBarController {
                let hitIDs = Set(hitItems.map(ObjectIdentifier.init))
                let matching = (tbc.viewControllers ?? []).filter { vc in
                    vc.tabBarItem.map { hitIDs.contains(ObjectIdentifier($0)) } == true
                }
                if !matching.isEmpty {
                    reclaimTabBarItems(matching, in: tbc)
                    for item in matching.compactMap(\.tabBarItem) {
                        reclaimed.insert(ObjectIdentifier(item))
                    }
                }
            } else {
                withReboundTabBarItems(hitItems) {
                    UIView.performWithoutAnimation {
                        let savedItems = bar.items
                        let savedSelected = bar.selectedItem
                        bar.setItems(nil, animated: false)
                        bar.layoutIfNeeded()
                        bar.setItems(savedItems, animated: false)
                        bar.selectedItem = savedSelected
                        bar.layoutIfNeeded()
                    }
                }
                for item in hitItems { reclaimed.insert(ObjectIdentifier(item)) }
            }
            if reclaimed.count == targetIDs.count { break }
        }
        let unreclaimed = unique.filter { !reclaimed.contains(ObjectIdentifier($0)) }
        rebindRetiredTabBarItems(unreclaimed)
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
                for nav in navs { nav.tabBarItem = UITabBarItem() }
                container.tabBar.layoutIfNeeded()
                for (nav, item) in zip(navs, saved) { nav.tabBarItem = item }
                container.tabBar.layoutIfNeeded()
            }
        }
    }

    /// Protect `items` against `bar` deallocating before `items` do. Anchors `bar`
    /// immediately only when `permanentlyCleared` is true (Exact's own cleared `TabController`, which
    /// is never reused) and `bar` already holds neither items nor a selection. For all other bars
    /// (including app-owned `UITabBarController.tabBar` and standalone `UITabBar`s), associates a
    /// non-retaining deallocation guard directly on `bar`.
    static func protectTabBarItems(_ items: [UITabBarItem], of controller: UITabBarController, permanentlyCleared: Bool = false) {
        protectTabBarItems(items, bar: controller.tabBar, permanentlyCleared: permanentlyCleared)
    }

    static func protectTabBarItems(_ items: [UITabBarItem], bar: UITabBar, permanentlyCleared: Bool = false) {
        guard !items.isEmpty else { return }
        if permanentlyCleared {
            let ids = Set(items.map(ObjectIdentifier.init))
            let holdsSelected = bar.selectedItem.map { ids.contains(ObjectIdentifier($0)) } == true
            let holdsItem = bar.items?.contains { ids.contains(ObjectIdentifier($0)) } == true
            if !holdsSelected && !holdsItem {
                anchorRetiredTabBar(bar, to: items)
                return
            }
        }
        recordCandidateTabBar(bar, for: items)
        if let existing = objc_getAssociatedObject(bar, &retiredTabBarGuardKey) as? RetiredTabBarDeallocGuard {
            existing.merge(items)
        } else {
            let guardObj = RetiredTabBarDeallocGuard(bar: bar, items: items)
            objc_setAssociatedObject(bar, &retiredTabBarGuardKey, guardObj, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }

    /// Protect `items` across every `UITabBarController` and standalone `UITabBar` subview
    /// in `owner`'s controller and view hierarchy.
    static func protectTabBarItems(_ items: [UITabBarItem], in owner: UIViewController) {
        var controllers: [UIViewController] = []
        var pending = [owner]
        while let vc = pending.popLast() {
            controllers.append(vc)
            pending += vc.children
        }
        var seenBars = Set<ObjectIdentifier>()
        for vc in controllers {
            guard let tbc = vc as? UITabBarController else { continue }
            let bar = tbc.tabBar
            seenBars.insert(ObjectIdentifier(bar))
            var all = items
            if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
            protectTabBarItems(all, bar: bar)
        }
        for vc in controllers.reversed() {
            guard let rootView = vc.viewIfLoaded else { continue }
            var views = [rootView]
            while let view = views.popLast() {
                if let bar = view as? UITabBar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                    var all = items
                    if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
                    protectTabBarItems(all, bar: bar)
                }
                views += view.subviews
            }
        }
    }
}
#endif
