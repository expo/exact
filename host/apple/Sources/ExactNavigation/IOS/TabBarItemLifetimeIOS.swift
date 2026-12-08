// Protects retained `UITabBarItem`s across `UITabBarController` and standalone
// `UITabBar` teardown so later `title`/`badgeValue` writes never hit UIKit's
// dangling unowned bar reference (`swift_abortRetainUnowned` on iOS 27.2).
#if os(iOS) || os(tvOS)
import ObjectiveC
import UIKit
import ExactKit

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

private final class RetiredTabBarBox: @unchecked Sendable {
    var bar: UITabBar
    weak var owner: UIViewController?
    private var observations: [NSKeyValueObservation] = []
    private var isReclaiming = false
    private var pendingPostStandalone: [WeakTabBarBox] = []
    private var pendingPostControllers: [WeakTabBarBox] = []
    private var watchEpoch: UInt64 = 0
    private var missedScansThisTurn = 0
    private var missedTurns = 0
    private var turnResetScheduled = false
    private var deferredRetryNeeded = false
    private static let maxSyncScansPerTurn = 1
    private static let maxFullScanTurns = 2

    var isWatching: Bool { !observations.isEmpty }

    init(_ bar: UITabBar) { self.bar = bar }

    deinit { invalidate() }

    func invalidate() {
        watchEpoch &+= 1
        for obs in observations { obs.invalidate() }
        observations = []
        pendingPostStandalone = []
        pendingPostControllers = []
        missedScansThisTurn = 0
        missedTurns = 0
        turnResetScheduled = false
        deferredRetryNeeded = false
    }

    @MainActor
    func watchForDeferredStandaloneBar(on item: UITabBarItem, owner: UIViewController? = nil) {
        invalidate()
        if let owner { self.owner = owner }
        let onPrior: @Sendable () -> Void = { [weak self, weak item] in
            guard let self, let item, Thread.isMainThread else { return }
            MainActor.assumeIsolated { self.prepareBeforeWrite(item) }
        }
        let onPost: @Sendable () -> Void = { [weak self, weak item] in
            guard let self, let item, Thread.isMainThread else { return }
            MainActor.assumeIsolated { self.finishAfterWrite(item) }
        }
        let handle: @Sendable (Bool) -> Void = { isPrior in
            if isPrior { onPrior() } else { onPost() }
        }
        var obs: [NSKeyValueObservation] = [
            item.observe(\.title, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.badgeValue, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.image, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.selectedImage, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.isEnabled, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.badgeColor, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.titlePositionAdjustment, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.imageInsets, options: [.prior]) { _, change in handle(change.isPrior) },
            item.observe(\.standardAppearance, options: [.prior]) { _, change in handle(change.isPrior) },
        ]
        #if os(iOS)
        obs.append(item.observe(\.scrollEdgeAppearance, options: [.prior]) { _, change in handle(change.isPrior) })
        #endif
        observations = obs
    }

    @MainActor
    private func rebindAnchor(_ item: UITabBarItem) {
        autoreleasepool {
            bar.items = [item]
            bar.layoutIfNeeded()
            bar.selectedItem = nil
            bar.setItems(nil, animated: false)
        }
    }

    @MainActor
    private func findLiveBars(containing item: UITabBarItem, shallowOnly: Bool) -> (controller: [UITabBar], standalone: [UITabBar]) {
        var controller: [UITabBar] = []
        var hidden: [UITabBar] = []
        var visible: [UITabBar] = []
        var seen = Set<ObjectIdentifier>()
        func visit(_ candidate: UITabBar) {
            guard candidate !== bar, seen.insert(ObjectIdentifier(candidate)).inserted,
                  candidate.items?.contains(where: { $0 === item }) == true else { return }
            if candidate.delegate is UITabBarController {
                controller.append(candidate)
            } else if NavigationHost.isEffectivelyVisible(candidate) {
                visible.append(candidate)
            } else {
                hidden.append(candidate)
            }
        }
        func scanLayersBounded(_ root: CALayer, allowTrailingFallback: Bool) {
            var visits = 0
            let visitBudget = allowTrailingFallback ? 256 : 64
            var stack: [(CALayer, Int)] = [(root, 0)]
            while let (layer, depth) = stack.popLast(), visits < visitBudget {
                visits += 1
                if let candidate = layer.delegate as? UITabBar { visit(candidate) }
                guard depth < 16, let children = layer.sublayers, !children.isEmpty else { continue }
                if children.count <= 16 {
                    for child in children { stack.append((child, depth + 1)) }
                } else if allowTrailingFallback {
                    // Within the accepted owner's subtree, probe only the trailing window of wide
                    // sibling lists so late `addSubview` bars under 18+ child views are discovered
                    // while earlier deep subtrees and unrelated windows stay O(1) with zero reads.
                    for child in children.suffix(4) { stack.append((child, depth + 1)) }
                }
            }
        }
        func scanLayersFull(_ root: CALayer) {
            var stack: [CALayer] = [root]
            while let layer = stack.popLast() {
                if let candidate = layer.delegate as? UITabBar { visit(candidate) }
                if let children = layer.sublayers, !children.isEmpty {
                    stack += children
                }
            }
        }
        let ownerWindow = owner?.viewIfLoaded?.window
        for scene in UIApplication.shared.connectedScenes {
            guard let windowScene = scene as? UIWindowScene else { continue }
            for window in windowScene.windows {
                if shallowOnly {
                    let isOwnerWindow = ownerWindow == nil || window === ownerWindow
                    scanLayersBounded(window.layer, allowTrailingFallback: false)
                    var controllers: [UIViewController] = window.rootViewController.map { [$0] } ?? []
                    var seenVCs = Set<ObjectIdentifier>()
                    while let vc = controllers.popLast() {
                        guard seenVCs.insert(ObjectIdentifier(vc)).inserted else { continue }
                        if let tbc = vc as? UITabBarController { visit(tbc.tabBar) }
                        if let view = vc.viewIfLoaded {
                            scanLayersBounded(view.layer, allowTrailingFallback: isOwnerWindow && vc === owner)
                        }
                        if let presented = vc.presentedViewController { controllers.append(presented) }
                        controllers += vc.children
                    }
                } else {
                    scanLayersFull(window.layer)
                }
            }
        }
        if let box = objc_getAssociatedObject(item, &candidateTabBarsKey) as? CandidateTabBarsBox {
            box.bars.removeAll { $0.bar == nil }
            for entry in box.bars {
                if let candidate = entry.bar { visit(candidate) }
            }
        }
        return (controller, hidden + visible)
    }

    @MainActor
    private func reclaimStandaloneBars(_ found: [UITabBar], for item: UITabBarItem) {
        for candidate in found {
            guard let savedItems = candidate.items, savedItems.contains(where: { $0 === item }) else { continue }
            for sibling in savedItems where sibling !== item && NavigationHost.hasDeferredStandaloneWatcher(sibling) {
                rebindAnchor(sibling)
            }
            let sync = objc_getAssociatedObject(candidate, &standaloneLiveSyncKey) as? StandaloneTabBarLiveSync
            let refresh = {
                UIView.performWithoutAnimation {
                    let savedSelected = candidate.selectedItem
                    let placeholder = UITabBarItem(title: "", image: nil, tag: 0)
                    candidate.setItems([placeholder], animated: false)
                    guard let held = candidate.items, held.count == 1, held[0] === placeholder else { return }
                    candidate.setItems(savedItems, animated: false)
                    if candidate.selectedItem == nil,
                       let current = candidate.items,
                       current.count == savedItems.count,
                       zip(current, savedItems).allSatisfy({ $0 === $1 }) {
                        candidate.selectedItem = savedSelected
                    }
                    candidate.setNeedsLayout()
                    candidate.layoutIfNeeded()
                }
            }
            if let sync { sync.withSuspendedRefresh(refresh) } else { refresh() }
            let finalItems = candidate.items ?? []
            if !finalItems.isEmpty {
                NavigationHost.disarmDeferredStandaloneWatchers(on: finalItems)
                NavigationHost.protectTabBarItems(finalItems, bar: candidate)
                NavigationHost.attachStandaloneLiveSync(for: finalItems, to: candidate)
            }
        }
    }

    @MainActor
    func rebindAnchorAndLimitToShallow(_ item: UITabBarItem) {
        guard !isReclaiming, !observations.isEmpty else { return }
        isReclaiming = true
        rebindAnchor(item)
        isReclaiming = false
        missedTurns = Self.maxFullScanTurns
        deferredRetryNeeded = false
    }

    @MainActor
    private func reclaimControllerBars(_ found: [UITabBar], for item: UITabBarItem) {
        for cb in found {
            guard let tbc = cb.delegate as? UITabBarController, tbc.tabBar === cb else { continue }
            var hasModernTabs = false
            var candidates: [UIViewController] = tbc.viewControllers ?? []
            if #available(iOS 18.0, tvOS 18.0, *), !tbc.tabs.isEmpty {
                hasModernTabs = true
                func collect(_ tabs: [UITab]) {
                    for tab in tabs {
                        if let vc = tab.viewController { candidates.append(vc) }
                        if let group = tab as? UITabGroup { collect(group.children) }
                    }
                }
                collect(tbc.tabs)
            }
            let barItemIDs = Set((cb.items ?? []).map(ObjectIdentifier.init))
            if barItemIDs.contains(ObjectIdentifier(item)) {
                var seen = Set<ObjectIdentifier>()
                let matching = candidates.filter {
                    $0.tabBarItem === item && seen.insert(ObjectIdentifier($0)).inserted
                }
                if !matching.isEmpty {
                    NavigationHost.reclaimTabBarItems(matching, in: tbc)
                }
                #if os(iOS)
                if !hasModernTabs, (tbc.viewControllers?.count ?? 0) > 5,
                   tbc.moreNavigationController.tabBarItem === item {
                    NavigationHost.reclaimMoreTabBarItem(in: tbc)
                }
                #endif
            }
            var finalItems = cb.items ?? []
            if !hasModernTabs {
                NavigationHost.mergeTabBarItems((tbc.viewControllers ?? []).compactMap(\.tabBarItem), into: &finalItems)
            }
            if !finalItems.isEmpty { NavigationHost.protectTabBarItems(finalItems, bar: cb) }
        }
    }

    @MainActor
    private func prepareBeforeWrite(_ item: UITabBarItem) {
        guard !isReclaiming, !observations.isEmpty else { return }
        let useShallow = missedTurns >= Self.maxFullScanTurns || missedScansThisTurn >= Self.maxSyncScansPerTurn
        let found = findLiveBars(containing: item, shallowOnly: useShallow)
        if !found.standalone.isEmpty {
            isReclaiming = true
            defer { isReclaiming = false }
            // Rebind onto the anchor bar before UIKit's setter runs so any freed intermediate
            // bar cannot trap; `finishAfterWrite` re-attaches and refreshes the live standalone bar.
            rebindAnchor(item)
            pendingPostStandalone = found.standalone.map(WeakTabBarBox.init)
            pendingPostControllers = found.controller.map(WeakTabBarBox.init)
            return
        }
        if !found.controller.isEmpty {
            isReclaiming = true
            defer { isReclaiming = false }
            // Rebind before UIKit's setter runs in case a scratch standalone bar touched `item`
            // and freed while `tbc` held it; `finishAfterWrite` reclaims `item` into `tbc.tabBar`.
            rebindAnchor(item)
            pendingPostControllers = found.controller.map(WeakTabBarBox.init)
            return
        }
        // No live bar holds `item`: overwrite any freed standalone bar reference onto our live
        // anchor bar before UIKit's setter executes (`swift_abortRetainUnowned` on iOS 27.2),
        // even past the full-tree scan budget.
        isReclaiming = true
        rebindAnchor(item)
        isReclaiming = false
        if missedTurns < Self.maxFullScanTurns {
            if missedScansThisTurn >= Self.maxSyncScansPerTurn {
                deferredRetryNeeded = true
            } else {
                missedScansThisTurn += 1
            }
            scheduleTurnReset(for: item)
        }
    }

    @MainActor
    private func finishAfterWrite(_ item: UITabBarItem) {
        guard !isReclaiming, !pendingPostStandalone.isEmpty || !pendingPostControllers.isEmpty else { return }
        let standalone = pendingPostStandalone.compactMap(\.bar)
        let controllers = pendingPostControllers.compactMap(\.bar)
        pendingPostStandalone = []
        pendingPostControllers = []
        isReclaiming = true
        defer { isReclaiming = false }
        invalidate()
        if !controllers.isEmpty { reclaimControllerBars(controllers, for: item) }
        if !standalone.isEmpty { reclaimStandaloneBars(standalone, for: item) }
    }

    @MainActor
    private func scheduleTurnReset(for item: UITabBarItem) {
        guard !turnResetScheduled else { return }
        turnResetScheduled = true
        let scheduledEpoch = watchEpoch
        DispatchQueue.main.async { [weak self, weak item] in
            guard let self else { return }
            MainActor.assumeIsolated {
                guard self.watchEpoch == scheduledEpoch else { return }
                self.turnResetScheduled = false
                self.missedScansThisTurn = 0
                let shouldRetry = self.deferredRetryNeeded
                self.deferredRetryNeeded = false
                guard !self.observations.isEmpty else { return }
                if shouldRetry, let item {
                    let found = self.findLiveBars(containing: item, shallowOnly: false)
                    if !found.standalone.isEmpty || !found.controller.isEmpty {
                        self.isReclaiming = true
                        self.invalidate()
                        if !found.controller.isEmpty { self.reclaimControllerBars(found.controller, for: item) }
                        if !found.standalone.isEmpty { self.reclaimStandaloneBars(found.standalone, for: item) }
                        self.isReclaiming = false
                        return
                    }
                }
                self.missedTurns += 1
            }
        }
    }
}

/// Associated directly onto a `UITabBar` without retaining it so the bar's items, selection,
/// and lifetime are never disturbed while the bar lives. Once the bar itself deallocates
/// (after `UITabBar.dealloc` and any subclass `deinit` release their references), any
/// externally still-live `UITabBarItem`s are reclaimed into surviving live bars or rebound
/// onto a fresh plain empty `UITabBar`.
private final class RetiredTabBarDeallocGuard {
    let barID: ObjectIdentifier
    var items: [WeakTabBarItemBox]
    weak var owner: UIViewController?

    init(bar: UITabBar, items: [UITabBarItem], owner: UIViewController? = nil) {
        self.barID = ObjectIdentifier(bar)
        self.items = items.map(WeakTabBarItemBox.init)
        self.owner = owner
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
        let dyingID = barID
        let savedOwner = owner
        guard !live.isEmpty else { return }
        // Runs synchronously on the main thread when a bar deallocates so immediate subsequent
        // `title`/`badgeValue` edits never dereference the freed bar; off-main dealloc defers to main.
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                NavigationHost.reconcileRetiredTabBarItems(live, excluding: dyingID, watchForDeferred: true, owner: savedOwner)
            }
        } else {
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    NavigationHost.reconcileRetiredTabBarItems(live, excluding: nil, watchForDeferred: true, owner: savedOwner)
                }
            }
        }
    }
}

private nonisolated(unsafe) var retiredTabBarsKey: UInt8 = 0
private nonisolated(unsafe) var retiredTabBarGuardKey: UInt8 = 0
private nonisolated(unsafe) var candidateTabBarsKey: UInt8 = 0
private nonisolated(unsafe) var standaloneLiveSyncKey: UInt8 = 0

/// Bridges live `UITabBarItem` property edits onto a standalone `UITabBar` after the item's owning
/// controller was previously held by a legacy `UITabBarController`. Measured on hosted iOS 27.2:
/// once a `UIViewController` has been in legacy `UITabBarController.viewControllers`, UIKit routes
/// `tabBarItem` notifications through that controller instead of any standalone `UITabBar`
/// displaying the item (even after the `UITabBarController` is emptied and deallocated). Associated
/// onto the standalone `UITabBar` with weak references to both bar and items so neither leaks.
/// Remove once Apple delivers `UITabBarItem` updates to standalone `UITabBar`s after legacy removal.
private final class StandaloneTabBarLiveSync: @unchecked Sendable {
    private struct Entry {
        weak var item: UITabBarItem?
        let observations: [NSKeyValueObservation]
    }
    private weak var bar: UITabBar?
    private var entries: [ObjectIdentifier: Entry] = [:]
    private weak var pendingItem: UITabBarItem?
    var isRefreshing = false

    init(bar: UITabBar) { self.bar = bar }

    deinit {
        for entry in entries.values {
            for obs in entry.observations { obs.invalidate() }
        }
    }

    @MainActor
    func withSuspendedRefresh(_ body: () -> Void) {
        let wasRefreshing = isRefreshing
        isRefreshing = true
        body()
        isRefreshing = wasRefreshing
        if !wasRefreshing, let pending = pendingItem {
            pendingItem = nil
            refreshIfContaining(pending)
        }
    }

    @MainActor
    func track(_ items: [UITabBarItem]) {
        prune()
        for item in items {
            let id = ObjectIdentifier(item)
            if entries[id]?.item != nil { continue }
            var obs: [NSKeyValueObservation] = [
                item.observe(\.title, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard (change.oldValue ?? nil) != (change.newValue ?? nil), let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.badgeValue, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard (change.oldValue ?? nil) != (change.newValue ?? nil), let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.image, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard (change.oldValue ?? nil) !== (change.newValue ?? nil), let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.selectedImage, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard (change.oldValue ?? nil) !== (change.newValue ?? nil), let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.isEnabled, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard change.oldValue != change.newValue, let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.badgeColor, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard (change.oldValue ?? nil) != (change.newValue ?? nil), let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.titlePositionAdjustment, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard change.oldValue != change.newValue, let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.imageInsets, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard change.oldValue != change.newValue, let item else { return }
                    self?.scheduleRefresh(for: item)
                },
                item.observe(\.standardAppearance, options: [.old, .new]) { [weak self, weak item] _, change in
                    guard (change.oldValue ?? nil) != (change.newValue ?? nil), let item else { return }
                    self?.scheduleRefresh(for: item)
                },
            ]
            #if os(iOS)
            obs.append(item.observe(\.scrollEdgeAppearance, options: [.old, .new]) { [weak self, weak item] _, change in
                guard (change.oldValue ?? nil) != (change.newValue ?? nil), let item else { return }
                self?.scheduleRefresh(for: item)
            })
            #endif
            entries[id] = Entry(item: item, observations: obs)
        }
    }

    @MainActor
    private func prune() {
        let liveIDs = Set((bar?.items ?? []).map(ObjectIdentifier.init))
        for (id, entry) in entries where entry.item == nil || !liveIDs.contains(id) {
            for obs in entry.observations { obs.invalidate() }
            entries.removeValue(forKey: id)
        }
    }

    private func scheduleRefresh(for item: UITabBarItem) {
        if Thread.isMainThread {
            MainActor.assumeIsolated { refreshIfContaining(item) }
        } else {
            DispatchQueue.main.async { [weak self, weak item] in
                guard let self, let item else { return }
                MainActor.assumeIsolated { self.refreshIfContaining(item) }
            }
        }
    }

    @MainActor
    private func refreshIfContaining(_ item: UITabBarItem) {
        // Re-entry while a `setItems` refresh runs records the changed item for a bounded
        // follow-up pass so mutations inside a `UITabBar` subclass's `setItems` are not lost.
        if isRefreshing {
            pendingItem = item
            return
        }
        isRefreshing = true
        defer {
            isRefreshing = false
            pendingItem = nil
        }
        var activeItem: UITabBarItem? = item
        var passes = 0
        while let currentItem = activeItem, passes < 4 {
            pendingItem = nil
            passes += 1
            guard let bar, !(bar.delegate is UITabBarController) else {
                prune()
                return
            }
            guard let savedItems = bar.items, savedItems.contains(where: { $0 === currentItem }) else {
                prune()
                return
            }
            UIView.performWithoutAnimation {
                let savedSelected = bar.selectedItem
                let placeholder = UITabBarItem(title: "", image: nil, tag: 0)
                bar.setItems([placeholder], animated: false)
                guard let held = bar.items, held.count == 1, held[0] === placeholder else { return }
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
            activeItem = pendingItem
        }
    }
}

extension NavigationHost {
    static func attachStandaloneLiveSync(for items: [UITabBarItem], to bar: UITabBar) {
        guard !(bar.delegate is UITabBarController), !items.isEmpty else { return }
        let sync = (objc_getAssociatedObject(bar, &standaloneLiveSyncKey) as? StandaloneTabBarLiveSync) ?? {
            let made = StandaloneTabBarLiveSync(bar: bar)
            objc_setAssociatedObject(bar, &standaloneLiveSyncKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            return made
        }()
        sync.track(items)
    }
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
    static func rebindRetiredTabBarItems(_ items: [UITabBarItem], watchForDeferred: Bool = false,
                                         owner: UIViewController? = nil) {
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
            let box: RetiredTabBarBox
            if let existing = objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarBox {
                existing.bar = rebind
                box = existing
            } else {
                let made = RetiredTabBarBox(rebind)
                objc_setAssociatedObject(item, &retiredTabBarsKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
                box = made
            }
            if watchForDeferred {
                box.watchForDeferredStandaloneBar(on: item, owner: owner)
            } else {
                box.invalidate()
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
    /// `stacks`) that displays Exact's offered `stacks`/`items`, leaving unrelated app-only bars untouched.
    static func protectDisplayedTabBars(in owner: UIViewController, stacks: [UIViewController] = [],
                                        items: [UITabBarItem] = []) {
        var targetIDs = Set(items.map(ObjectIdentifier.init))
        for item in stacks.compactMap(\.tabBarItem) { targetIDs.insert(ObjectIdentifier(item)) }
        let stackIDs = Set(stacks.map(ObjectIdentifier.init))
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            var barItems = bar.items ?? []
            if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar {
                let adoptsStack = (tbc.viewControllers ?? []).contains { stackIDs.contains(ObjectIdentifier($0)) }
                    || stacks.contains { vc in
                        if vc.tabBarController === tbc { return true }
                        if #available(iOS 18.0, tvOS 18.0, *), vc.tab?.tabBarController === tbc { return true }
                        return false
                    }
                let hasTargetItem = barItems.contains { targetIDs.contains(ObjectIdentifier($0)) }
                guard adoptsStack || hasTargetItem else { continue }
                var hasModernTabs = false
                if #available(iOS 18.0, tvOS 18.0, *) { hasModernTabs = !tbc.tabs.isEmpty }
                if !hasModernTabs {
                    mergeTabBarItems((tbc.viewControllers ?? []).compactMap(\.tabBarItem), into: &barItems)
                }
                if !barItems.isEmpty { protectTabBarItems(barItems, bar: bar, owner: owner) }
            } else {
                let matched = barItems.filter { targetIDs.contains(ObjectIdentifier($0)) }
                guard !matched.isEmpty else { continue }
                protectTabBarItems(barItems, bar: bar, owner: owner)
                attachStandaloneLiveSync(for: matched, to: bar)
            }
        }
    }

    static func isEffectivelyVisible(_ bar: UITabBar) -> Bool {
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
                                            excludingBarIDs: Set<ObjectIdentifier> = [],
                                            alreadyReclaimed: Set<ObjectIdentifier> = [],
                                            preferredBar: UITabBar? = nil, rebindUnreclaimed: Bool = true,
                                            watchForDeferred: Bool = false, owner: UIViewController? = nil) {
        var unique: [UITabBarItem] = []
        mergeTabBarItems(items, into: &unique)
        guard !unique.isEmpty else { return }
        let targetIDs = Set(unique.map(ObjectIdentifier.init))
        var reclaimIDs = targetIDs
        var offscreenCandidates: [UITabBar] = []
        var hiddenWindowCandidates: [UITabBar] = []
        var visibleCandidates: [UITabBar] = []
        var seenBars = excludingBarIDs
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
        if let preferredBar, dyingBarID != preferredID, !excludingBarIDs.contains(preferredID!) {
            candidates.append(preferredBar)
        }
        var reclaimed = alreadyReclaimed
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
                                       tbc.selectedTab == nil || tbc.selectedTab === savedTabs.first,
                                       let savedSelectedTab, Self.containsTab(savedSelectedTab, in: savedTabs) {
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
                        let postCycleResponder = findFirstResponderInScene(of: tbc.viewIfLoaded?.window)
                        let callbackClaimedFocus = postCycleResponder != nil
                            && postCycleResponder !== savedResponder
                            && !(postCycleResponder is ExactView)
                        if !callbackClaimedFocus, let responder = savedResponder, !responder.isFirstResponder,
                           responderWindow(responder) != nil, responder.canBecomeFirstResponder {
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
                        if !liveItems.isEmpty {
                            protectTabBarItems(liveItems, bar: bar)
                        }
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
                let sync = objc_getAssociatedObject(bar, &standaloneLiveSyncKey) as? StandaloneTabBarLiveSync
                let savedItems = bar.items ?? []
                let runCycle = {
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
                if let sync { sync.withSuspendedRefresh(runCycle) } else { runCycle() }
                let finalItems = bar.items ?? []
                let finalIDs = Set(finalItems.map(ObjectIdentifier.init))
                for item in hitItems where finalIDs.contains(ObjectIdentifier(item)) {
                    reclaimed.insert(ObjectIdentifier(item))
                }
                for item in finalItems { reclaimIDs.insert(ObjectIdentifier(item)) }
                if !finalItems.isEmpty {
                    disarmDeferredStandaloneWatchers(on: finalItems)
                    protectTabBarItems(finalItems, bar: bar)
                    attachStandaloneLiveSync(for: finalItems, to: bar)
                }
            }
        }
        let reclaimedItems = unique.filter { reclaimed.contains(ObjectIdentifier($0)) }
        if !reclaimedItems.isEmpty {
            disarmDeferredStandaloneWatchers(on: reclaimedItems)
        }
        if rebindUnreclaimed {
            let unreclaimed = unique.filter { !reclaimed.contains(ObjectIdentifier($0)) }
            rebindRetiredTabBarItems(unreclaimed, watchForDeferred: watchForDeferred, owner: owner)
        }
    }

    static func disarmDeferredStandaloneWatchers(on items: [UITabBarItem]) {
        for item in items {
            if let box = objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarBox {
                box.invalidate()
            }
        }
    }

    fileprivate static func hasDeferredStandaloneWatcher(_ item: UITabBarItem) -> Bool {
        (objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarBox)?.isWatching == true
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

    static func protectTabBarItems(_ items: [UITabBarItem], bar: UITabBar, owner: UIViewController? = nil) {
        guard !items.isEmpty else { return }
        recordCandidateTabBar(bar, for: items)
        if let existing = objc_getAssociatedObject(bar, &retiredTabBarGuardKey) as? RetiredTabBarDeallocGuard {
            existing.merge(items, owner: owner)
        } else {
            let guardObj = RetiredTabBarDeallocGuard(bar: bar, items: items, owner: owner)
            objc_setAssociatedObject(bar, &retiredTabBarGuardKey, guardObj, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }

    /// Clear `bar`'s deallocation guard once `bar` has already been emptied and every item has been
    /// reclaimed or rebound off `bar`, so `bar.dealloc` does not redundantly cycle newly mounted tabs.
    static func disarmRetiredTabBarGuard(on bar: UITabBar) {
        if let existing = objc_getAssociatedObject(bar, &retiredTabBarGuardKey) as? RetiredTabBarDeallocGuard {
            existing.items = []
        }
        objc_setAssociatedObject(bar, &retiredTabBarGuardKey, nil, .OBJC_ASSOCIATION_ASSIGN)
    }

    /// Protect `items` across every `UITabBarController` and standalone `UITabBar` subview
    /// in `owner`'s controller and view hierarchy, plus any `UITabBarController` already
    /// adopting `stacks` inside an unloaded wrapper whose `children` are not yet populated.
    static func protectTabBarItems(_ items: [UITabBarItem], in owner: UIViewController, stacks: [UIViewController] = []) {
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            var all = items
            if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
            protectTabBarItems(all, bar: bar, owner: owner)
        }
    }

    @available(iOS 18.0, tvOS 18.0, *)
    private static func containsTab(_ target: UITab, in tabs: [UITab]) -> Bool {
        for tab in tabs {
            if tab === target { return true }
            if let group = tab as? UITabGroup, containsTab(target, in: group.children) { return true }
        }
        return false
    }

    /// Reconcile `items` after an accepted `tabContainer` handoff: protects displayed bars in
    /// `owned`, adopting controllers, and external scene windows; reclaims offered/prior items held
    /// by surviving standalone or external bars without rebuilding accepted `UITab` containers or
    /// unrelated app-only bars; and rebinds any item left pointing at a scratch bar that deallocated.
    static func reconcileAcceptedHandoffItems(_ items: [UITabBarItem], in owned: UIViewController,
                                              stacks: [UIViewController] = [],
                                              excluding retiringBarID: ObjectIdentifier? = nil,
                                              excludingBarIDs: Set<ObjectIdentifier> = [],
                                              alreadyReclaimed: Set<ObjectIdentifier> = []) {
        protectDisplayedTabBars(in: owned, stacks: stacks, items: items)
        var all = items
        mergeTabBarItems(stacks.compactMap(\.tabBarItem), into: &all)
        guard !all.isEmpty else { return }
        var skipBars = excludingBarIDs
        var claimed = alreadyReclaimed
        if #available(iOS 18.0, tvOS 18.0, *) {
            for bar in discoveredTabBars(in: owned, stacks: stacks) {
                if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar, !tbc.tabs.isEmpty {
                    // Never rebuild a modern `UITab`-backed controller's bar (`setTabs`). Reclaim
                    // stacks whose `tabBarItem` is currently in `bar.items` via `reclaimTabBarItems`
                    // so any freed scratch standalone bar reference is cleared while keeping `UITab`
                    // live updates attached to `bar` with zero `setTabs` / `didSelectTab` calls.
                    skipBars.insert(ObjectIdentifier(bar))
                    let barItemIDs = Set((bar.items ?? []).map(ObjectIdentifier.init))
                    let matchingStacks = stacks.filter { stack in
                        stack.tabBarItem.map { barItemIDs.contains(ObjectIdentifier($0)) } == true
                    }
                    if !matchingStacks.isEmpty {
                        reclaimTabBarItems(matchingStacks, in: tbc)
                    }
                    for item in bar.items ?? [] { claimed.insert(ObjectIdentifier(item)) }
                }
            }
        }
        reconcileRetiredTabBarItems(all, excluding: retiringBarID, excludingBarIDs: skipBars,
                                    alreadyReclaimed: claimed, watchForDeferred: true, owner: owned)
    }

    /// Once `owner` enters a window during `mount` (before `didMove(toParent:)`), reclaim any
    /// standalone `UITabBar` subviews in `owner` holding `items` so iOS 27.2's scene-backed visual
    /// provider binds live `title`/`badgeValue` updates immediately during `didMove(toParent:)`.
    static func reconcileMountedStandaloneTabBars(in owner: UIViewController, items: [UITabBarItem]) {
        guard !items.isEmpty else { return }
        let targetIDs = Set(items.map(ObjectIdentifier.init))
        let standalone = discoveredTabBars(in: owner).filter { bar in
            guard bar.window != nil, !(bar.delegate is UITabBarController),
                  let barItems = bar.items else { return false }
            return barItems.contains { targetIDs.contains(ObjectIdentifier($0)) }
        }
        guard !standalone.isEmpty else { return }
        var toReconcile: [UITabBarItem] = []
        for bar in standalone {
            if let barItems = bar.items { mergeTabBarItems(barItems, into: &toReconcile) }
        }
        reconcileRetiredTabBarItems(toReconcile, rebindUnreclaimed: false)
    }

    /// After `owner` completes `didMove(toParent:)`, protect any lazily built tab bars (`viewDidLoad`
    /// or `didMove(toParent:)`), reclaim any watched items adopted by a lazy `UITabBarController`
    /// (clearing any scratch standalone bar touched during `viewDidLoad`/`didMove`) before disarming
    /// their deferred watchers, and reclaim any standalone `UITabBar` added during `didMove(toParent:)`.
    static func reconcilePostMountAppTabBars(in owner: UIViewController, stacks: [UIViewController]) {
        protectDisplayedTabBars(in: owner, stacks: stacks)
        var controllerOwned: [UITabBarItem] = []
        var lateStandaloneItems: [UITabBarItem] = []
        for bar in discoveredTabBars(in: owner, stacks: stacks) {
            if let tbc = bar.delegate as? UITabBarController, tbc.tabBar === bar {
                var hasModernTabs = false
                if #available(iOS 18.0, tvOS 18.0, *) { hasModernTabs = !tbc.tabs.isEmpty }
                let barItems = bar.items ?? []
                let barItemIDs = Set(barItems.map(ObjectIdentifier.init))
                var adoptedStacks: [UIViewController] = []
                var seenStacks = Set<ObjectIdentifier>()
                for vc in (tbc.viewControllers ?? []) + stacks {
                    let adoptedByTBC: Bool
                    if vc.tabBarController === tbc {
                        adoptedByTBC = true
                    } else if #available(iOS 18.0, tvOS 18.0, *), vc.tab?.tabBarController === tbc {
                        adoptedByTBC = true
                    } else {
                        adoptedByTBC = false
                    }
                    guard adoptedByTBC, seenStacks.insert(ObjectIdentifier(vc)).inserted else { continue }
                    adoptedStacks.append(vc)
                }
                let inBarWatched = adoptedStacks.filter { stack in
                    guard let item = stack.tabBarItem else { return false }
                    return barItemIDs.contains(ObjectIdentifier(item)) && hasDeferredStandaloneWatcher(item)
                }
                if !inBarWatched.isEmpty {
                    reclaimTabBarItems(inBarWatched, in: tbc)
                }
                #if os(iOS)
                if !hasModernTabs, (tbc.viewControllers?.count ?? 0) > 5,
                   let moreItem = tbc.moreNavigationController.tabBarItem,
                   barItemIDs.contains(ObjectIdentifier(moreItem)),
                   hasDeferredStandaloneWatcher(moreItem) {
                    reclaimMoreTabBarItem(in: tbc)
                }
                #endif
                for stack in adoptedStacks {
                    guard let item = stack.tabBarItem,
                          !barItemIDs.contains(ObjectIdentifier(item)),
                          let box = objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarBox,
                          box.isWatching else { continue }
                    // Items not displayed in `tbc.tabBar.items` (UITab-backed stacks or >5 overflow
                    // stacks) cannot be reclaimed into `tbc.tabBar`; rebind onto the live anchor
                    // and cap future scans to shallow so later scratch standalone bars stay safe
                    // with zero deep hierarchy scans.
                    box.rebindAnchorAndLimitToShallow(item)
                }
                let finalBarItems = bar.items ?? []
                var guardedItems = finalBarItems
                if !hasModernTabs {
                    mergeTabBarItems((tbc.viewControllers ?? []).compactMap(\.tabBarItem), into: &guardedItems)
                }
                if !guardedItems.isEmpty {
                    protectTabBarItems(guardedItems, bar: bar)
                }
                if !finalBarItems.isEmpty {
                    mergeTabBarItems(finalBarItems, into: &controllerOwned)
                }
            } else if bar.window != nil, let barItems = bar.items, barItems.contains(where: hasDeferredStandaloneWatcher) {
                mergeTabBarItems(barItems, into: &lateStandaloneItems)
            }
        }
        if !controllerOwned.isEmpty {
            disarmDeferredStandaloneWatchers(on: controllerOwned)
        }
        if !lateStandaloneItems.isEmpty {
            reconcileRetiredTabBarItems(lateStandaloneItems, rebindUnreclaimed: false)
        }
    }

    /// Observe whether `responder` was explicitly resigned during `body` rather than involuntarily
    /// losing first responder because its view or selected tab controller was detached from `container`.
    /// Measured on iOS 27.2 across `UITextField`, `UITextView`, custom `UIView`, and `UIViewController`
    /// responders: explicit `resignFirstResponder()` queries `TabController.canBecomeFirstResponder`
    /// while `responder.isFirstResponder` is `true` and `selected`/its view are still owned by `container`,
    /// whereas `removeFromSuperview()` queries after clearing `isFirstResponder` and containment stealing
    /// (`thief.addChild(tab); thief.view.addSubview(tab.view)`) queries after detaching `selected`/view.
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
                // An earlier direct read of `tabController.canBecomeFirstResponder` while focused
                // must not mask a subsequent involuntary resign during `removeFromSuperview()`.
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
        // If neither `selected` nor `responder` left `container` during `body()`, losing first responder
        // was explicit (including under a custom non-Exact focusable ancestor) rather than view detachment.
        return !leavingWindow && !involuntaryRebase && isStillOwnedByContainer()
        #else
        body()
        return false
        #endif
    }

    /// Re-bind `UITabBarItem` live updates on a destination `UITabBarController` that synchronously
    /// adopted Exact's legacy `viewControllers` stacks before Exact's retiring `TabController` was
    /// cleared. Measured on hosted iOS 27.2: clearing Exact's retiring `TabController` can leave the
    /// destination bar holding the original items while ignoring subsequent `title`/`badgeValue` edits
    /// until its `viewControllers` are cycled through a placeholder.
    func rebindAdoptedTabBarControllers(in owned: UIViewController, owning navs: [UIViewController],
                                        excluding retiring: UITabBarController,
                                        term: Int) -> (barIDs: Set<ObjectIdentifier>, itemIDs: Set<ObjectIdentifier>) {
        func stillCurrent() -> Bool {
            tabOwnerTerm == term && tabOwner === owned && presenter.session != nil
        }
        var reboundBars = Set<ObjectIdentifier>()
        var reboundItems = Set<ObjectIdentifier>()
        let navIDs = Set(navs.map(ObjectIdentifier.init))
        guard !navIDs.isEmpty, stillCurrent() else { return (reboundBars, reboundItems) }
        var pending: [UIViewController] = [owned]
        for nav in navs {
            if let tbc = nav.tabBarController, tbc !== retiring {
                pending.append(tbc)
            }
        }
        var seen = Set<ObjectIdentifier>()
        while let vc = pending.popLast() {
            guard stillCurrent() else { return (reboundBars, reboundItems) }
            guard seen.insert(ObjectIdentifier(vc)).inserted else { continue }
            if let dest = vc as? UITabBarController, dest !== retiring {
                var hasModernTabs = false
                if #available(iOS 18.0, tvOS 18.0, *) { hasModernTabs = !dest.tabs.isEmpty }
                if !hasModernTabs,
                   let destVCs = dest.viewControllers,
                   destVCs.contains(where: { navIDs.contains(ObjectIdentifier($0)) }) {
                    let destSelected = dest.selectedViewController
                    #if os(iOS)
                    let selectedMore = destVCs.count > 5 && destSelected === dest.moreNavigationController
                    let destCustomizable = dest.customizableViewControllers
                    let savedMoreItem: UITabBarItem? = destVCs.count > 5 ? dest.moreNavigationController.tabBarItem : nil
                    #endif
                    let placeholder = UIViewController()
                    var restored = false
                    UIView.performWithoutAnimation {
                        dest.setViewControllers([placeholder], animated: false)
                        // Always recover `dest` if it still holds our temporary placeholder (even if
                        // a callback retired Exact's term without installing replacement controllers).
                        guard let held = dest.viewControllers,
                              held.count == 1, held[0] === placeholder else { return }
                        var idxHits = 0
                        var vcHits = 0
                        let idxObs = dest.observe(\.selectedIndex, options: []) { _, _ in idxHits += 1 }
                        let vcObs = dest.observe(\.selectedViewController, options: []) { _, _ in vcHits += 1 }
                        #if os(iOS)
                        var customHits = 0
                        var moreItemHits = 0
                        let customObs = dest.observe(\.customizableViewControllers, options: []) { _, _ in customHits += 1 }
                        let moreItemObs: NSKeyValueObservation? = destVCs.count > 5
                            ? dest.moreNavigationController.observe(\.tabBarItem, options: []) { _, _ in moreItemHits += 1 }
                            : nil
                        #endif
                        dest.setViewControllers(destVCs, animated: false)
                        idxObs.invalidate()
                        vcObs.invalidate()
                        #if os(iOS)
                        customObs.invalidate()
                        moreItemObs?.invalidate()
                        #endif
                        guard let current = dest.viewControllers,
                              current.count == destVCs.count,
                              zip(current, destVCs).allSatisfy({ $0 === $1 }) else { return }
                        // Measured on iOS 27.2: `super.setViewControllers` fires `selectedIndex` KVO once
                        // and `selectedViewController` KVO zero times; an explicit subclass assignment
                        // (including `selectedIndex = 0` or `selectedViewController = destVCs[0]`) produces
                        // `idxHits > 1` or `vcHits > 0` and must not be overwritten back to `destSelected`.
                        let explicitSelection = idxHits > 1 || vcHits > 0
                        let keptDefaultSelection = !explicitSelection
                            && (dest.selectedViewController == nil || dest.selectedViewController === destVCs.first)
                        #if os(iOS)
                        // Measured on iOS 27.2: `super.setViewControllers` fires `customizableViewControllers`
                        // KVO once and `moreNavigationController.tabBarItem` KVO zero times; explicit subclass
                        // assignments produce `customHits > 1` / `moreItemHits > 0` and must be preserved.
                        let currentCustom = dest.customizableViewControllers
                        let keptDefaultCustomizable = customHits <= 1
                            && (currentCustom == nil || (currentCustom!.count == destVCs.count
                                && zip(currentCustom!, destVCs).allSatisfy { $0 === $1 }))
                        if keptDefaultCustomizable {
                            dest.customizableViewControllers = destCustomizable
                        }
                        if let savedMoreItem, moreItemHits == 0 {
                            dest.moreNavigationController.tabBarItem = savedMoreItem
                        }
                        if keptDefaultSelection {
                            if selectedMore {
                                dest.selectedViewController = dest.moreNavigationController
                            } else if let destSelected, destSelected !== destVCs.first,
                                      destVCs.contains(where: { $0 === destSelected }) {
                                dest.selectedViewController = destSelected
                            }
                        }
                        #else
                        if keptDefaultSelection, let destSelected, destSelected !== destVCs.first,
                           destVCs.contains(where: { $0 === destSelected }) {
                            dest.selectedViewController = destSelected
                        }
                        #endif
                        dest.tabBar.setNeedsLayout()
                        dest.tabBar.layoutIfNeeded()
                        restored = true
                    }
                    guard stillCurrent() else { return (reboundBars, reboundItems) }
                    if restored {
                        var destItems = (dest.viewControllers ?? []).compactMap(\.tabBarItem)
                        #if os(iOS)
                        if (dest.viewControllers?.count ?? 0) > 5,
                           let moreItem = dest.moreNavigationController.tabBarItem {
                            destItems.append(moreItem)
                        }
                        #endif
                        Self.protectTabBarItems(destItems, bar: dest.tabBar)
                        reboundBars.insert(ObjectIdentifier(dest.tabBar))
                        for item in destItems { reboundItems.insert(ObjectIdentifier(item)) }
                    }
                }
            }
            guard stillCurrent() else { return (reboundBars, reboundItems) }
            pending += vc.children
        }
        return (reboundBars, reboundItems)
    }
}
#endif
