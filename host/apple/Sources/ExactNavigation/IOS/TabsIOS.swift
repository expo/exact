// @ref LLP 1141.002 D2 — Exact's tab container built from `UITab`s
// (`UITabBarController.tabs`, iOS 18), which two presentations need and
// `viewControllers` cannot reach: the app's search tab as a `UISearchTab`
// (LLP 1141.002 D1, D3), and, @ref LLP 1116.004 D1.1, on an iPad the root
// tab bar whose placement the author left unsaid as UIKit's sidebar-adaptable
// bar (`mode = .tabSidebar`): a sidebar in a regular width, the tab bar in a
// compact one, which UIKit switches between. An iPad's bar is built from
// `UITab`s whatever its placement, so a placement that changes switches the
// mode and keeps the container; a phone's only for a search tab. A bar of
// more than five tabs keeps the `viewControllers` path, as do iOS 17, tvOS
// and a phone's bar with no search tab (NavigationTabsIOS.swift): in a
// compact width UIKit lists a sixth tab under More, which Exact follows
// through More's navigation controller, and on the `UITab` path More shows
// a tab's routes but `selectedViewController` names the tab's own emptied
// controller (iPadOS 27, measured), which that following does not handle.
//
// Each `UITab` provides the tab's existing stack (`tabStacks`), so what a
// tab holds and the router's handshake are the same on both paths:
// `shouldSelectTab` asks `mayShow` with the tab's controller, and
// `didSelectTab` is `followUIKit`. UIKit sends `didSelectTab` for a
// selection made in code too (iOS 26 and 27, measured), which `followUIKit`
// takes as the router's own. Tab identity is the panel's `id`; a
// `UISearchTab`'s identifier is UIKit's, so tabs are found by object.
#if os(iOS) || os(tvOS)
import ObjectiveC
import UIKit
import ExactKit

/// Transient state for cold-launch `tabContainer` handoff, re-entrancy serialization,
/// and retired `UITabBarItem` protection (`NavigationTabsIOS.swift`, `TabsIOS.swift`).
struct TabHandoffState {
    var replaying = false
    var replayPending = false
    var asking = false
    var generation: UInt64 = 0
    var pendingAppContainer = false
    var suppressingSelection = false
    weak var detachingOwner: UIViewController?
    var redetachOwner = false
    /// Non-nil while Exact's `UITab`s are transiently released during cold-launch handoff;
    /// holds the prior `builtSearch` index so re-entrant `sync()`/`checkTabs()`/`syncItems()`
    /// continue treating the container as `UITab`-backed.
    var detachedBuiltSearch: Int??
    /// Pre-handoff `UITabBarItem`s (including displaced originals) protected if handoff aborts via `retireTabs()`.
    var priorItems: [UITabBarItem] = []
    /// Stack controllers temporarily swapped out because a retained `UITab` kept `UIViewController.tab != nil`.
    var replacedPinnedStacks: [(panel: UInt32, original: UIViewController, replacement: UIViewController)] = []
}

private final class WeakTabBarItemBox {
    weak var item: UITabBarItem?
    init(_ item: UITabBarItem) { self.item = item }
}

private final class RetiredTabBarsBox {
    var bars: [UITabBar] = []
}

/// Anchors a retiring `UITabBar` onto any still-live `UITabBarItem`s once its owning
/// controller finishes deallocating, without mutating a live app container.
private final class RetiredTabBarDeallocGuard: @unchecked Sendable {
    let bar: UITabBar
    var items: [WeakTabBarItemBox]

    init(bar: UITabBar, items: [UITabBarItem]) {
        self.bar = bar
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
        let bar = self.bar
        let items = self.items
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                guard bar.window == nil else { return }
                // Clear `bar` inside its own pool before reading weak `items` so references
                // held only by `bar` drop first.
                autoreleasepool {
                    NavigationHost.clearDetachedTabBar(bar)
                }
                let live = items.compactMap(\.item)
                if !live.isEmpty {
                    NavigationHost.anchorRetiredTabBar(bar, to: live)
                }
            }
        }
    }
}

private final class RetiredTabBarGuardBag {
    var guards: [RetiredTabBarDeallocGuard] = []

    func protect(_ items: [UITabBarItem], of bar: UITabBar) {
        if let existing = guards.first(where: { $0.bar === bar }) {
            existing.merge(items)
        } else {
            guards.append(RetiredTabBarDeallocGuard(bar: bar, items: items))
        }
    }
}

private nonisolated(unsafe) var retiredTabBarsKey: UInt8 = 0
private nonisolated(unsafe) var retiredTabBarGuardKey: UInt8 = 0

/// A hidden tab bar's UIKit wrappers can remain visible to accessibility.
/// Hide only the wrappers that hold the bar alone.
final class TabController: UITabBarController {
    private weak var hostRef: NavigationHost?
    var host: NavigationHost? {
        get { hostRef?.livePresenter != nil ? hostRef : nil }
        set { hostRef = newValue }
    }
    /// How many of UIKit's changes of these tabs are under way, one within another, how many of their ends are doing what
    /// they left, and how many of those the layout, and what is left (`NavigationHost.whileTabsChange`).
    var changes = 0, ends = 0, layingOut = 0, left = LeftToTabsChange()
    /// The tabs' roots with routes pushed over them, and those routes, as UIKit held them when the innermost change began, with
    /// those it has between stacks from a change around it; and the routes that count as dropped (`moved(root:)`).
    var moving: [(root: RouteController, pushed: [RouteController])] = [], dropped: [RouteController] = []
    private weak var barGroup: UIView?
    private var hidGroup = false
    #if os(iOS)
    /// Ends the editor's carry after UIKit's outermost tab change, even if a nested size-class change armed it.
    var finishEditorMove: (() -> Void)?
    let mark = TabMark()
    #endif

    #if os(iOS)
    /// UIKit changes which tabs its bar and More hold within a trait change (LLP 1075.003 §9.16).
    override func traitCollectionDidChange(_ previous: UITraitCollection?) {
        guard let host, host.tabController === self else { return super.traitCollectionDidChange(previous) }
        host.whileTabsChange(self, sizeClassChange: previous.map(hasKnownSizeClassChange) ?? false) {
            super.traitCollectionDidChange(previous)
        }
    }
    #endif

    /// Whether a size class differs from `previous`'s with none of them unspecified, as one is while the container enters
    /// or leaves a window.
    func hasKnownSizeClassChange(from previous: UITraitCollection) -> Bool {
        let now = traitCollection
        guard previous.horizontalSizeClass != now.horizontalSizeClass || previous.verticalSizeClass != now.verticalSizeClass else { return false }
        return [previous.horizontalSizeClass, previous.verticalSizeClass, now.horizontalSizeClass, now.verticalSizeClass]
            .allSatisfy { $0 != .unspecified }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        syncBarAccessibility()
        // The accessory's place can move with no change to its size, which its content view's layout would report
        #if os(iOS)
        if #available(iOS 26.0, *) { (bottomAccessory?.contentView as? TabAccessoryContent)?.layoutChanged?() }
        for view in view.subviews where view is BarBadgeOverlay { view.setNeedsLayout() }
        #endif
    }

    func syncBarAccessibility() {
        let hidden: Bool
        if #available(iOS 18.0, tvOS 18.0, *) { hidden = isTabBarHidden } else { hidden = tabBar.isHidden }
        guard hidden else { restoreBarAccessibility(); return }
        // A wrapper with another subview holds what UIKit still shows where the bar was: the accessory, or in a
        // vertical bar (the iPhone Duo) the navigation's Back and bar buttons
        var group: UIView = tabBar
        while let parent = group.superview, parent !== view, parent.subviews.count == 1 { group = parent }
        guard group !== tabBar else { restoreBarAccessibility(); return }
        if barGroup !== group {
            restoreBarAccessibility()
            barGroup = group
        }
        if !group.accessibilityElementsHidden {
            group.accessibilityElementsHidden = true
            hidGroup = true
        }
    }

    private func restoreBarAccessibility() {
        if hidGroup { barGroup?.accessibilityElementsHidden = false }
        barGroup = nil
        hidGroup = false
    }
}

extension NavigationHost {
    /// Whether the root's tabs are built from `UITab`s: on iOS 18 and later,
    /// five or fewer, which no width lists under More, of an iPad, or of a
    /// phone with a search tab.
    func buildsTabs(_ tabs: NavigationTabs) -> Bool {
        #if os(iOS)
        guard #available(iOS 18.0, tvOS 18.0, *), tabs.panels.count <= 5 else { return false }
        return UIDevice.current.userInterfaceIdiom == .pad || Self.searchTab(tabs) != nil
        #else
        return false
        #endif
    }

    /// The app's search tab: the first whose `rel` holds the token `search`,
    /// ASCII case-insensitively (LLP 1141.002 D1, `Kernel::root_tabs`).
    static func searchTab(_ tabs: NavigationTabs) -> Int? {
        tabs.tabs.firstIndex { tab in
            (tab.props["rel"] ?? "").split(whereSeparator: { $0 == " " || $0 == "\t" || $0 == "\n" || $0 == "\r" || $0 == "\u{0C}" })
                .contains { $0.lowercased() == "search" }
        }
    }

    /// Whether the bar adapts to a sidebar (LLP 1116.004 D1.1): an iPad, the
    /// placement unsaid (`unsaid`, the kernel's reading of the layout), and
    /// the bar the platform's, not the authored tablist the agent paints or
    /// one written `appearance: none`.
    func sidebarAdapts(_ tabs: NavigationTabs, unsaid: Bool) -> Bool {
        UIDevice.current.userInterfaceIdiom == .pad && unsaid && !ExactEnv.authoredChrome
            && !(tabs.tablist.wrote("appearance") && tabs.tablist.style["appearance"]?.string == "none")
    }

    /// The tabs for `navs`, the stacks in tab order: a `UISearchTab` for
    /// the search tab, else a `UITab` whose identifier is its panel's `id`.
    @available(iOS 18.0, tvOS 18.0, *)
    func makeTabs(_ navs: [UIViewController], _ tabs: NavigationTabs) -> [UITab] {
        let search = Self.searchTab(tabs)
        return zip(tabs.panels, navs).enumerated().map { index, pair in
            let (panel, nav) = pair
            if index == search { return UISearchTab { _ in nav } }
            return UITab(title: "", image: nil, identifier: panel.props["id"] ?? "panel-\(panel.id)") { _ in nav }
        }
    }

    /// Fill `container` with tabs for `navs`, selecting tab `selected`.
    @available(iOS 18.0, tvOS 18.0, *)
    func buildTabs(_ container: UITabBarController, _ navs: [UIViewController], _ tabs: NavigationTabs, unsaid: Bool, selected: Int) {
        let made = makeTabs(navs, tabs)
        builtTabs = made
        // The faces `syncItems` already wrote on each stack's item
        for (index, nav) in navs.enumerated() {
            let spring = tabs.tabs.indices.contains(index) && TabFace(tabs.tabs[index]).springload
            #if os(iOS)
            nav.tabBarItem.isSpringLoaded = false
            #endif
            writeBuiltTab(index, item: nav.tabBarItem, title: nav.title ?? "", springload: spring)
        }
        #if os(iOS)
        container.mode = sidebarAdapts(tabs, unsaid: unsaid) ? .tabSidebar : .tabBar
        #endif
        container.setTabs(made, animated: false)
        if made.indices.contains(selected) { container.selectedTab = made[selected] }
        let search = Self.searchTab(tabs)
        presenter.session?.log("navigation: the tabs are UITabs (\(sidebarAdapts(tabs, unsaid: unsaid) ? "a sidebar on a regular width" : "a tab bar")\(search.map { ", tab \($0) the search tab" } ?? ""))")
        // The search tab's form is its root's field's: build its panel now, after this first frame, so the bar knows
        // it before a person can reach it (a panel is otherwise built when its tab is first selected)
        if let search, search != selected, tabs.panels.indices.contains(search) {
            let panel = tabs.panels[search].id
            presenter.afterBatch { [weak self, weak presenter = livePresenter] in
                guard let self, let presenter, logicalChildren[panel]?.isEmpty != false, tabPanels.contains(panel) else { return }
                presenter.session?.buildTabs([panel])
            }
        }
    }

    /// Whether Exact's container currently uses the iOS 18+ `UITab` path, including while
    /// `builtTabs` are transiently released during cold-launch `tabContainer` handoff.
    var usesBuiltTabs: Bool { !builtTabs.isEmpty || tabHandoff.detachedBuiltSearch != nil }

    /// Whether the tabs as built differ from what the root's tabs now ask
    /// for: the path, or the search tab (`reshape`).
    func builtTabsChanged(_ p: Projection) -> Bool {
        guard tabController != nil, tabOwner === tabController, let tabs = p.tabs else { return false }
        let wanted = buildsTabs(tabs)
        let currentSearch = tabHandoff.detachedBuiltSearch ?? builtSearch
        return wanted != usesBuiltTabs || wanted && currentSearch != Self.searchTab(tabs)
    }

    /// An iPad's bar as its placement now is (each batch): the sidebar while
    /// it is unsaid, the tab bar once the author places or draws it.
    func followSidebar(_ p: Projection) {
        #if os(iOS)
        guard #available(iOS 18.0, tvOS 18.0, *), !builtTabs.isEmpty, UIDevice.current.userInterfaceIdiom == .pad, let container = tabController,
              tabOwner === container, let tabs = p.tabs, let kernel = presenter.rootTabs[p.root.id] else { return }
        let mode: UITabBarController.Mode = sidebarAdapts(tabs, unsaid: kernel.unsaid) ? .tabSidebar : .tabBar
        guard container.mode != mode else { return }
        container.mode = mode
        presenter.session?.log("navigation: the tabs are \(mode == .tabSidebar ? "a sidebar on a regular width" : "a tab bar") now")
        #endif
    }

    /// The built search tab's index.
    var builtSearch: Int? {
        guard #available(iOS 18.0, tvOS 18.0, *) else { return nil }
        return builtTabs.firstIndex { $0 is UISearchTab }
    }

    /// The tab whose `UITab` is `tab`.
    func tabIndex(ofTab tab: AnyObject) -> Int? { builtTabs.firstIndex { $0 === tab } }

    /// Tab `index`'s controller for UIKit's `tab`: its own stack, or for a
    /// tab not Exact's (UIKit's More) the controller UIKit gives it.
    @available(iOS 18.0, tvOS 18.0, *)
    func controller(ofTab tab: UITab) -> UIViewController? {
        tabIndex(ofTab: tab).flatMap(tabStack) ?? tab.viewController
    }

    /// Snapshot of Exact's `UITab`s taken before releasing them for `askTabContainer` so a declined
    /// handoff restores `tabs`-hatch configuration, order, selection, compact order, and prominent tab state.
    struct BuiltTabsState {
        let tabs: [Any]
        let selectedIdentifier: String?
        let displayOrder: [String]
        let compactIdentifiers: [String]?
        let prominentIdentifier: String?
    }

    struct DeclinedTabSnapshot {
        let viewControllers: [UIViewController]?
        let customizableViewControllers: [UIViewController]?
        let restoreCustomizable: Bool
        weak var selected: UIViewController?
        let selectedWasMounted: Bool
        let wasInMoreList: Bool
        let preAskRouterTab: Int
        let preAskTabItems: [String]
        let builtState: BuiltTabsState?
    }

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
    static func anchorRetiredTabBar(_ bar: UITabBar, to items: [UITabBarItem]) {
        clearDetachedTabBar(bar)
        for item in items {
            let box = (objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarsBox) ?? {
                let made = RetiredTabBarsBox()
                objc_setAssociatedObject(item, &retiredTabBarsKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
                return made
            }()
            if !box.bars.contains(where: { $0 === bar }) {
                box.bars.append(bar)
            }
        }
    }

    /// Rebind `items` onto a transient `UITabBar` across `body` so any dangling unowned bar reference
    /// left by a deallocated scratch `UITabBarController` during a declined `tabContainer` call is
    /// replaced before UIKit reads `tabBarItem` while restoring Exact's container. Measured on
    /// iOS 27.2 with `MallocScribble=1`: without rebinding first, `container.setTabs` traps in
    /// `swift_abortRetainUnowned` when the declined closure installed stacks into a local
    /// `UITabBarController` that deallocated before returning `nil`. Remove once Apple fixes
    /// `UITabBarItem`'s unowned bar reference on `UITabBarController` teardown.
    private static func withReboundTabBarItems(_ items: [UITabBarItem], _ body: () -> Void) {
        guard !items.isEmpty else { return body() }
        let rebind = UITabBar()
        rebind.items = items
        rebind.layoutIfNeeded()
        rebind.selectedItem = nil
        rebind.items = nil
        body()
        anchorRetiredTabBar(rebind, to: items)
    }

    /// Protect `items` against `bar` deallocating before `items` do. Anchors `bar`
    /// immediately only when `permanentlyCleared` is true (Exact's own cleared `TabController`, which
    /// is never reused) and `bar` already holds neither items nor a selection. For all other
    /// controllers (including app-owned `UITabBarController`s and custom containers hosting a
    /// standalone `UITabBar`), attaches a deallocation guard on `owner` so `bar` is cleared and
    /// anchored only once `owner` finishes deallocating.
    static func protectTabBarItems(_ items: [UITabBarItem], of controller: UITabBarController, permanentlyCleared: Bool = false) {
        protectTabBarItems(items, of: controller, bar: controller.tabBar, permanentlyCleared: permanentlyCleared)
    }

    static func protectTabBarItems(_ items: [UITabBarItem], of owner: UIViewController, bar: UITabBar, permanentlyCleared: Bool = false) {
        guard !items.isEmpty else { return }
        if permanentlyCleared && bar.items?.isEmpty != false && bar.selectedItem == nil {
            anchorRetiredTabBar(bar, to: items)
            return
        }
        let bag = (objc_getAssociatedObject(owner, &retiredTabBarGuardKey) as? RetiredTabBarGuardBag) ?? {
            let made = RetiredTabBarGuardBag()
            objc_setAssociatedObject(owner, &retiredTabBarGuardKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            return made
        }()
        bag.protect(items, of: bar)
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
            protectTabBarItems(all, of: tbc, bar: bar)
        }
        for vc in controllers.reversed() {
            guard let rootView = vc.viewIfLoaded else { continue }
            var views = [rootView]
            while let view = views.popLast() {
                if let bar = view as? UITabBar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                    var all = items
                    if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
                    protectTabBarItems(all, of: vc, bar: bar)
                }
                views += view.subviews
            }
        }
    }

    /// Swap in a disposable placeholder `UITab` before calling `setTabs([])`. Measured on iOS 27.2:
    /// `setTabs([])` alone leaves the previously selected tab's stack retained inside UIKit's
    /// selection state until replaced by another tab, keeping `UIViewController.tab` non-nil and
    /// triggering `"UIViewController cannot be shared between multiple UITab"` on handoff.
    /// Remove once `setTabs([])` releases the selected tab synchronously in UIKit.
    @available(iOS 18.0, tvOS 18.0, *)
    static func clearTabsWithPlaceholder(_ container: UITabBarController) {
        let placeholder = UITab(title: "", image: nil, identifier: "exact.handoff") { _ in UIViewController() }
        container.setTabs([placeholder], animated: false)
        if container.tabs.contains(where: { $0 === placeholder }) {
            container.selectedTab = placeholder
        }
        if !container.tabs.isEmpty {
            container.setTabs([], animated: false)
        }
    }

    /// Empty Exact's retiring `TabController` without firing delegate callbacks or synthetic selection presses.
    func clearExactTabController(_ container: UITabBarController) {
        UIView.performWithoutAnimation {
            withMutedTabProxy {
                if #available(iOS 18.0, tvOS 18.0, *), !container.tabs.isEmpty {
                    Self.clearTabsWithPlaceholder(container)
                } else if container.viewControllers?.isEmpty == false {
                    container.setViewControllers([], animated: false)
                }
            }
        }
    }

    /// Restore Exact's tab bar controller after `tabContainer` returned `nil`.
    func restoreAfterDeclinedTabContainer(_ container: UITabBarController, tabs: NavigationTabs,
                                          snapshot: DeclinedTabSnapshot, expectedGen: UInt64) {
        var navs = tabPanels.compactMap { tabStacks[$0] }
        if let builtState = snapshot.builtState {
            restoreBuiltTabs(container, navs, tabs: tabs, snapshot: snapshot, state: builtState, expectedGen: expectedGen)
            return
        }
        var unpinnedForeign = false
        var replacements: [ObjectIdentifier: UIViewController] = [:]
        var unpinnedNewNavs: [UINavigationController] = []
        if #available(iOS 18.0, tvOS 18.0, *), navs.contains(where: { $0.tab != nil }) {
            detachForeignTabAssociations(navs, excluding: container)
            guard tabHandoff.generation == expectedGen, tabController === container else { return }
            for (panel, nav) in zip(tabPanels, navs) where nav.tab != nil {
                guard let fresh = unpinSingleStack(panel: panel, old: nav, expectedGen: expectedGen) else {
                    if tabHandoff.generation != expectedGen || tabController !== container { return }
                    continue
                }
                if let oldNav = nav as? UINavigationController {
                    retireStack(oldNav)
                    guard tabHandoff.generation == expectedGen, tabController === container else { return }
                }
                replacements[ObjectIdentifier(nav)] = fresh
                if let newNav = fresh as? UINavigationController { unpinnedNewNavs.append(newNav) }
                unpinnedForeign = true
            }
            if unpinnedForeign { navs = tabPanels.compactMap { tabStacks[$0] } }
        }
        let translatedOrder = snapshot.viewControllers?.map { replacements[ObjectIdentifier($0)] ?? $0 }
        let order: [UIViewController]
        if let translatedOrder, translatedOrder.count == navs.count,
           Set(translatedOrder.map(ObjectIdentifier.init)) == Set(navs.map(ObjectIdentifier.init)) {
            order = translatedOrder
        } else {
            order = navs
        }
        let restoredSelected = snapshot.selected.map { replacements[ObjectIdentifier($0)] ?? $0 }
        let selectedDetached = snapshot.selectedWasMounted
            && snapshot.selected?.viewIfLoaded?.isDescendant(of: container.view) != true
        let routerMoved = routerTab != snapshot.preAskRouterTab
        if selectedDetached || unpinnedForeign || container.viewControllers?.count != order.count || navs.contains(where: { !isHeldByExact($0, in: container) }) {
            detachStolenStacks(navs, in: container)
            guard tabHandoff.generation == expectedGen, tabController === container else { return }
            Self.withReboundTabBarItems(order.compactMap(\.tabBarItem)) {
                withMutedTabProxy {
                    // Measured on iOS 27.2: setting `setViewControllers(order)` directly when `order`
                    // equals `container.viewControllers` is a UIKit no-op that leaves a stolen selected
                    // stack's view unmounted; cycling through a placeholder forces UIKit to re-add it.
                    // Remove once UIKit re-embeds detached views on identical `setViewControllers`.
                    container.setViewControllers([UIViewController()], animated: false)
                    container.setViewControllers(order, animated: false)
                    #if os(iOS)
                    if snapshot.restoreCustomizable {
                        container.customizableViewControllers = snapshot.customizableViewControllers?.map {
                            replacements[ObjectIdentifier($0)] ?? $0
                        }
                    }
                    if order.count > 5 {
                        let oldMore = adoptedMore
                        adoptMore(container.moreNavigationController)
                        if primaryNavigation === oldMore {
                            primaryNavigation = (routesStack(routerTab) ?? tabStack(routerTab)) as? UINavigationController
                        }
                    }
                    if routerMoved, navs.indices.contains(routerTab) {
                        container.selectedViewController = moreTab == routerTab ? container.moreNavigationController : navs[routerTab]
                    } else if snapshot.wasInMoreList {
                        container.selectedViewController = container.moreNavigationController
                    } else if let selected = restoredSelected, order.contains(where: { $0 === selected }) {
                        container.selectedViewController = selected
                    } else if navs.indices.contains(routerTab) {
                        container.selectedViewController = navs[routerTab]
                    }
                    let targetForMore = routerMoved && navs.indices.contains(routerTab) ? navs[routerTab] : restoredSelected
                    if order.count > 5,
                       snapshot.wasInMoreList || moreTab != nil
                           || order.firstIndex(where: { $0 === targetForMore }).map({ $0 >= 4 }) == true {
                        syncNextTurn()
                    }
                    #else
                    if routerMoved, navs.indices.contains(routerTab) {
                        container.selectedViewController = navs[routerTab]
                    } else if let selected = restoredSelected, order.contains(where: { $0 === selected }) {
                        container.selectedViewController = selected
                    } else if navs.indices.contains(routerTab) {
                        container.selectedViewController = navs[routerTab]
                    }
                    #endif
                }
                container.viewIfLoaded?.layoutIfNeeded()
            }
        }
        if !replayingHatches, tabHandoff.generation == expectedGen, tabController === container {
            for newNav in unpinnedNewNavs {
                prepareRoutes(newNav.stackRoutes.compactMap { $0 as? RouteController }, in: newNav)
            }
        }
    }

    @available(iOS 18.0, tvOS 18.0, *)
    private struct BuiltTabSnapshot {
        weak var existing: UITab?
        let identifier: String
        let title: String
        let subtitle: String?
        let image: UIImage?
        let selectedImage: UIImage?
        let badgeValue: String?
        let isEnabled: Bool?
        let accessibilityIdentifier: String?
        let accessibilityLabel: String?
        let accessibilityHint: String?
        let accessibilityValue: String?
        let accessibilityTraits: UIAccessibilityTraits
        let isAccessibilityElement: Bool
        let accessibilityUserInputLabels: [String]?
        let isHidden: Bool
        let isHiddenByDefault: Bool
        let allowsHiding: Bool
        let preferredPlacement: UITab.Placement
        let userInfo: Any?
        #if os(iOS)
        let isSpringLoaded: Bool
        let automaticallyActivatesSearch: Bool?
        #endif

        init(_ tab: UITab) {
            existing = tab
            identifier = tab.identifier
            title = tab.title
            subtitle = tab.subtitle
            image = tab.image
            if #available(iOS 26.1, tvOS 26.1, *) { selectedImage = tab.selectedImage } else { selectedImage = nil }
            badgeValue = tab.badgeValue
            if #available(iOS 18.4, tvOS 18.4, *) { isEnabled = tab.isEnabled } else { isEnabled = nil }
            accessibilityIdentifier = tab.accessibilityIdentifier
            accessibilityLabel = tab.accessibilityLabel
            accessibilityHint = tab.accessibilityHint
            accessibilityValue = tab.accessibilityValue
            accessibilityTraits = tab.accessibilityTraits
            isAccessibilityElement = tab.isAccessibilityElement
            accessibilityUserInputLabels = tab.accessibilityUserInputLabels
            isHidden = tab.isHidden
            isHiddenByDefault = tab.isHiddenByDefault
            allowsHiding = tab.allowsHiding
            preferredPlacement = tab.preferredPlacement
            userInfo = tab.userInfo
            #if os(iOS)
            isSpringLoaded = tab.isSpringLoaded
            if #available(iOS 26.0, *), let search = tab as? UISearchTab {
                automaticallyActivatesSearch = search.automaticallyActivatesSearch
            } else {
                automaticallyActivatesSearch = nil
            }
            #endif
        }

        func apply(to tab: UITab) {
            tab.title = title
            tab.subtitle = subtitle
            tab.image = image
            if #available(iOS 26.1, tvOS 26.1, *) { tab.selectedImage = selectedImage }
            tab.badgeValue = badgeValue
            if #available(iOS 18.4, tvOS 18.4, *), let isEnabled { tab.isEnabled = isEnabled }
            tab.accessibilityIdentifier = accessibilityIdentifier
            tab.accessibilityLabel = accessibilityLabel
            tab.accessibilityHint = accessibilityHint
            tab.accessibilityValue = accessibilityValue
            tab.accessibilityTraits = accessibilityTraits
            tab.isAccessibilityElement = isAccessibilityElement
            tab.accessibilityUserInputLabels = accessibilityUserInputLabels
            tab.isHidden = isHidden
            tab.isHiddenByDefault = isHiddenByDefault
            tab.allowsHiding = allowsHiding
            tab.preferredPlacement = preferredPlacement
            tab.userInfo = userInfo
            #if os(iOS)
            tab.isSpringLoaded = isSpringLoaded
            if #available(iOS 26.0, *), let search = tab as? UISearchTab, let activates = automaticallyActivatesSearch {
                search.automaticallyActivatesSearch = activates
            }
            #endif
        }
    }

    private static func transferTabBarItem(from source: UIViewController, to target: UIViewController) {
        let item = source.tabBarItem
        source.tabBarItem = UITabBarItem()
        target.tabBarItem = item
    }

    /// Replace a stack whose `UIViewController.tab` is still pinned by an externally retained `UITab`
    /// with a fresh controller of the same kind holding its routes, so UIKit never sees two `UITab`s
    /// share one controller. Verifies `expectedGen` after `makeNavigation` so a re-entrant retirement
    /// inside `navigationHatch(built: true)` never publishes a replacement into a retired or successor host.
    @available(iOS 18.0, tvOS 18.0, *)
    private func unpinSingleStack(panel: UInt32, old: UIViewController, expectedGen: UInt64) -> UIViewController? {
        let fresh: UIViewController
        if let oldNav = old as? UINavigationController {
            let routes = oldNav.stackRoutes.compactMap { $0 as? RouteController }
            let newNav = makeNavigation(first: routes.first?.node, lazy: routes.isEmpty)
            guard tabHandoff.generation == expectedGen, tabStacks[panel] === old else {
                release(newNav)
                return nil
            }
            oldNav.setViewControllers([], animated: false)
            guard tabHandoff.generation == expectedGen, tabStacks[panel] === old else {
                release(newNav)
                return nil
            }
            newNav.title = oldNav.title
            Self.transferTabBarItem(from: oldNav, to: newNav)
            if !routes.isEmpty {
                newNav.setViewControllers(routes, animated: false)
                watchPops(newNav)
            }
            if primaryNavigation === oldNav { primaryNavigation = newNav }
            fresh = newNav
        } else if let oldPlain = old as? PlainTab {
            let route = oldPlain.route
            oldPlain.show(nil)
            guard tabHandoff.generation == expectedGen, tabStacks[panel] === old else { return nil }
            let newPlain = PlainTab()
            newPlain.host = self
            newPlain.title = oldPlain.title
            Self.transferTabBarItem(from: oldPlain, to: newPlain)
            newPlain.show(route)
            fresh = newPlain
        } else if let oldPending = old as? PendingTab {
            let child = oldPending.children.first
            if let child {
                detachFromParent(child)
                guard tabHandoff.generation == expectedGen, tabStacks[panel] === old else { return nil }
            }
            let newPending = PendingTab(navigation: oldPending.navigation)
            newPending.title = oldPending.title
            Self.transferTabBarItem(from: oldPending, to: newPending)
            if let child { newPending.install(child) }
            fresh = newPending
        } else if tabSplits[panel]?.controller === old {
            detachFromParent(old)
            guard tabHandoff.generation == expectedGen, tabStacks[panel] === old else { return nil }
            let wrapper = PendingTab(navigation: true)
            wrapper.title = old.title
            Self.transferTabBarItem(from: old, to: wrapper)
            wrapper.install(old)
            fresh = wrapper
        } else {
            return nil
        }
        guard tabHandoff.generation == expectedGen, tabStacks[panel] === old else {
            if let nav = fresh as? UINavigationController { release(nav) }
            return nil
        }
        tabStacks[panel] = fresh
        return fresh
    }

    /// Swap only stacks whose `UIViewController.tab` remained non-nil after `detachBuiltTabsForHandoff`
    /// (for example, when app code retained Exact's `UITab` during `tabs` event 0).
    func unpinRetainedTabsForHandoff(expectedGen: UInt64) -> [(panel: UInt32, original: UIViewController, replacement: UIViewController)] {
        guard #available(iOS 18.0, tvOS 18.0, *) else { return [] }
        var replaced: [(panel: UInt32, original: UIViewController, replacement: UIViewController)] = []
        for panel in tabPanels {
            guard tabHandoff.generation == expectedGen else { break }
            guard let old = tabStacks[panel], old.tab != nil,
                  let fresh = unpinSingleStack(panel: panel, old: old, expectedGen: expectedGen) else { continue }
            replaced.append((panel, old, fresh))
        }
        if tabHandoff.generation != expectedGen {
            for (_, original, replacement) in replaced {
                if let freshNav = replacement as? UINavigationController { release(freshNav) }
                if let origNav = original as? UINavigationController { retireStack(origNav) }
            }
            return []
        }
        return replaced
    }

    /// Move routes back from temporary unpinned replacements after `tabContainer` returned `nil`,
    /// restoring the original stacks so Exact can reuse any externally retained `UITab`s.
    func restoreUnpinnedTabsAfterDecline(_ replaced: [(panel: UInt32, original: UIViewController, replacement: UIViewController)],
                                         in container: UITabBarController, expectedGen: UInt64) {
        guard !replaced.isEmpty else { return }
        detachForeignTabAssociations(replaced.map(\.replacement), excluding: container)
        for (panel, original, replacement) in replaced {
            guard tabHandoff.generation == expectedGen, tabController === container else {
                if let freshNav = replacement as? UINavigationController { release(freshNav) }
                if let origNav = original as? UINavigationController { retireStack(origNav) }
                continue
            }
            detachFromParent(replacement)
            guard tabHandoff.generation == expectedGen, tabController === container else {
                if let freshNav = replacement as? UINavigationController { release(freshNav) }
                if let origNav = original as? UINavigationController { retireStack(origNav) }
                continue
            }
            original.title = replacement.title
            Self.transferTabBarItem(from: replacement, to: original)
            if let origNav = original as? UINavigationController, let freshNav = replacement as? UINavigationController {
                let routes = freshNav.stackRoutes.compactMap { $0 as? RouteController }
                freshNav.setViewControllers([], animated: false)
                guard tabHandoff.generation == expectedGen, tabController === container else {
                    release(freshNav)
                    retireStack(origNav)
                    continue
                }
                if !routes.isEmpty {
                    origNav.setViewControllers(routes, animated: false)
                    watchPops(origNav)
                }
                if primaryNavigation === freshNav { primaryNavigation = origNav }
                tabStacks[panel] = original
                retireStack(freshNav)
            } else if let origPlain = original as? PlainTab, let freshPlain = replacement as? PlainTab {
                let route = freshPlain.route
                freshPlain.show(nil)
                guard tabHandoff.generation == expectedGen, tabController === container else { continue }
                origPlain.show(route)
                tabStacks[panel] = original
            } else if let origPending = original as? PendingTab, let freshPending = replacement as? PendingTab {
                let child = freshPending.children.first
                if let child {
                    detachFromParent(child)
                    guard tabHandoff.generation == expectedGen, tabController === container else { continue }
                }
                if let child { origPending.install(child) }
                tabStacks[panel] = original
            } else if replacement is PendingTab, tabSplits[panel]?.controller === original {
                detachFromParent(original)
                guard tabHandoff.generation == expectedGen, tabController === container else { continue }
                tabStacks[panel] = original
            } else {
                tabStacks[panel] = original
            }
        }
    }

    /// Retire original pinned stacks after `tabContainer` accepted their unpinned replacements.
    func retireUnpinnedOriginalStacks(_ replaced: [(panel: UInt32, original: UIViewController, replacement: UIViewController)],
                                      prepareFresh: Bool = true) {
        for (panel, original, replacement) in replaced {
            if let origNav = original as? UINavigationController { retireStack(origNav) }
            if prepareFresh, !replayingHatches, tabStacks[panel] === replacement,
               let freshNav = replacement as? UINavigationController {
                prepareRoutes(freshNav.stackRoutes.compactMap { $0 as? RouteController }, in: freshNav)
            }
        }
    }

    /// Detach any stolen `UITab`s from foreign `UITabBarController`s inside an autoreleasepool so
    /// UIKit releases `UIViewController.tab` before Exact restores its own `UITab`s.
    private func detachForeignTabAssociations(_ navs: [UIViewController], excluding container: UITabBarController,
                                              keeping preserved: [AnyObject] = []) {
        guard #available(iOS 18.0, tvOS 18.0, *) else { return }
        autoreleasepool {
            var foreignControllers: [UITabBarController] = []
            var stolenTabs: [UITab] = []
            for nav in navs {
                guard let foreignTab = nav.tab, !preserved.contains(where: { $0 === foreignTab }) else { continue }
                stolenTabs.append(foreignTab)
                if let foreignTBC = foreignTab.tabBarController, foreignTBC !== container,
                   !foreignControllers.contains(where: { $0 === foreignTBC }) {
                    foreignControllers.append(foreignTBC)
                }
            }
            func prune(_ tabs: [UITab]) -> [UITab] {
                var kept: [UITab] = []
                for tab in tabs where !stolenTabs.contains(where: { $0 === tab }) {
                    if let group = tab as? UITabGroup {
                        let filtered = prune(group.children)
                        if filtered.count != group.children.count { group.children = filtered }
                    }
                    kept.append(tab)
                }
                return kept
            }
            for foreignTBC in foreignControllers {
                let remaining = prune(foreignTBC.tabs)
                if remaining.isEmpty {
                    Self.clearTabsWithPlaceholder(foreignTBC)
                } else {
                    if let selected = foreignTBC.selectedTab, stolenTabs.contains(where: { $0 === selected }) {
                        foreignTBC.selectedTab = remaining.first
                    }
                    foreignTBC.setTabs(remaining, animated: false)
                }
            }
        }
    }

    /// Release Exact's `UITab`s before calling `askTabContainer` so an app container that calls
    /// `setTabs(...)` synchronously with the offered stacks does not hit UIKit's
    /// "UIViewController cannot be shared between multiple UITab" exception. Because `hasTabHatches`
    /// reflects the linked `(tabs, tabContainer)` hook pair, a module that registers tab hooks and
    /// declines `tabContainer` still undergoes this detach/restore cycle once at cold launch.
    func detachBuiltTabsForHandoff(_ container: UITabBarController) -> BuiltTabsState? {
        guard #available(iOS 18.0, tvOS 18.0, *), !builtTabs.isEmpty else { return nil }
        // Drain Exact's `UITab` instances inside one pool so UIKit releases each stack's
        // `UIViewController.tab` association before app code runs `setTabs(...)`.
        return autoreleasepool {
            let existing = builtTabs.compactMap { $0 as? UITab }
            guard !existing.isEmpty else { return nil }
            let searchIndex = builtSearch
            var prominent: String?
            #if os(iOS)
            if #available(iOS 27.0, *) { prominent = container.prominentTabIdentifier }
            #endif
            let state = BuiltTabsState(
                tabs: existing.map(BuiltTabSnapshot.init),
                selectedIdentifier: container.selectedTab?.identifier,
                displayOrder: container.tabs.map(\.identifier),
                compactIdentifiers: container.compactTabIdentifiers,
                prominentIdentifier: prominent
            )
            tabHandoff.detachedBuiltSearch = .some(searchIndex)
            builtTabs = []
            UIView.performWithoutAnimation {
                withMutedTabProxy {
                    Self.clearTabsWithPlaceholder(container)
                }
            }
            return state
        }
    }

    /// Restore Exact's `UITab`s after `askTabContainer` returned `nil`, preserving any `tabs` hatch
    /// configuration, display order, compact order, selection, and prominent tab identifier. Reuses
    /// only Exact's own still-retained `UITab`s when unparented and controller-compatible, and unpins
    /// any stack still bound to a foreign retained `UITab` so Exact never adopts foreign identifiers
    /// or shares a controller across two `UITab`s.
    func restoreBuiltTabs(_ container: UITabBarController, _ navs: [UIViewController], tabs: NavigationTabs,
                          snapshot: DeclinedTabSnapshot, state: BuiltTabsState, expectedGen: UInt64) {
        defer {
            if tabHandoff.generation == expectedGen {
                tabHandoff.detachedBuiltSearch = nil
            }
        }
        guard #available(iOS 18.0, tvOS 18.0, *) else { return }
        let snapshots = state.tabs.compactMap { $0 as? BuiltTabSnapshot }
        let keptTabs: [AnyObject] = snapshots.compactMap(\.existing)
        detachForeignTabAssociations(navs, excluding: container, keeping: keptTabs)
        guard tabHandoff.generation == expectedGen, tabController === container else { return }
        let stolen = navs.contains { $0.parent != nil || $0.viewIfLoaded?.superview != nil }
        if stolen {
            detachStolenStacks(navs, in: container)
            guard tabHandoff.generation == expectedGen, tabController === container else { return }
        }
        let search = Self.searchTab(tabs)
        var missingSnapshotIndices: [Int] = []
        var unpinnedNewNavs: [UINavigationController] = []
        var made: [UITab] = []
        made.reserveCapacity(tabs.panels.count)
        for (index, (panel, initialNav)) in zip(tabs.panels, navs).enumerated() {
            var nav = initialNav
            if snapshots.indices.contains(index), let reused = snapshots[index].existing,
               reused.parent == nil,
               reused.tabBarController == nil || reused.tabBarController === container,
               nav.tab == nil || nav.tab === reused {
                snapshots[index].apply(to: reused)
                made.append(reused)
                continue
            }
            if nav.tab != nil {
                guard let unpinned = unpinSingleStack(panel: panel.id, old: nav, expectedGen: expectedGen) else {
                    if tabHandoff.generation != expectedGen || tabController !== container { return }
                    continue
                }
                if let oldNav = nav as? UINavigationController {
                    retireStack(oldNav)
                    guard tabHandoff.generation == expectedGen, tabController === container else { return }
                }
                if let newNav = unpinned as? UINavigationController { unpinnedNewNavs.append(newNav) }
                nav = unpinned
            }
            let identifier = snapshots.indices.contains(index) ? snapshots[index].identifier : (panel.props["id"] ?? "panel-\(panel.id)")
            let tab: UITab = index == search
                ? UISearchTab { _ in nav }
                : UITab(title: "", image: nil, identifier: identifier) { _ in nav }
            if snapshots.indices.contains(index) {
                snapshots[index].apply(to: tab)
            } else {
                missingSnapshotIndices.append(index)
            }
            made.append(tab)
        }
        guard tabHandoff.generation == expectedGen, tabController === container else { return }
        guard made.count == tabs.panels.count else { syncNextTurn(); return }
        builtTabs = made
        tabHandoff.detachedBuiltSearch = nil
        let restoredItems = tabs.panels.compactMap { tabStacks[$0.id]?.tabBarItem }
        let byID = Dictionary(made.map { ($0.identifier, $0) }, uniquingKeysWith: { first, _ in first })
        let ordered = state.displayOrder.compactMap { byID[$0] }
        let finalTabs = ordered.count == made.count ? ordered : made
        let changedFaceIndices = tabItems.indices.filter {
            !snapshot.preAskTabItems.indices.contains($0) || snapshot.preAskTabItems[$0] != tabItems[$0]
        }
        let refreshIndices = Set(missingSnapshotIndices).union(changedFaceIndices)
        let routerMoved = routerTab != snapshot.preAskRouterTab
        Self.withReboundTabBarItems(restoredItems) {
            for index in refreshIndices.sorted() where tabs.panels.indices.contains(index) {
                guard let nav = tabStacks[tabs.panels[index].id] else { continue }
                let spring = tabs.tabs.indices.contains(index) && TabFace(tabs.tabs[index]).springload
                #if os(iOS)
                nav.tabBarItem.isSpringLoaded = false
                #endif
                writeBuiltTab(index, item: nav.tabBarItem, title: nav.title ?? "", springload: spring)
            }
            UIView.performWithoutAnimation {
                withMutedTabProxy {
                    container.setTabs(finalTabs, animated: false)
                    container.compactTabIdentifiers = state.compactIdentifiers
                    if routerMoved, made.indices.contains(routerTab) {
                        container.selectedTab = made[routerTab]
                    } else if let id = state.selectedIdentifier, let chosen = byID[id] {
                        container.selectedTab = chosen
                    } else if made.indices.contains(routerTab) {
                        container.selectedTab = made[routerTab]
                    }
                    #if os(iOS)
                    if #available(iOS 27.0, *) { container.prominentTabIdentifier = state.prominentIdentifier }
                    #endif
                }
            }
            container.viewIfLoaded?.layoutIfNeeded()
        }
        guard tabHandoff.generation == expectedGen, tabController === container else { return }
        #if os(iOS)
        refollowTabBarWish()
        if !builtTabs.isEmpty { followSearchTab() }
        #endif
        if !replayingHatches {
            for newNav in unpinnedNewNavs {
                prepareRoutes(newNav.stackRoutes.compactMap { $0 as? RouteController }, in: newNav)
            }
        }
    }

    /// What tab `index` shows of its face on its `UITab`: the title, the
    /// image (both states), the badge and enablement as its item has them,
    /// and its test id. A search tab with no symbol or label has UIKit's
    /// magnifying glass and "Search" (LLP 1141.002 D1), again once the
    /// author's are gone: those of a search tab nobody has customized.
    func writeBuiltTab(_ index: Int, item: UITabBarItem, title: String, springload: Bool = false) {
        guard #available(iOS 18.0, tvOS 18.0, *), builtTabs.indices.contains(index), let tab = builtTabs[index] as? UITab else { return }
        let platform = tab is UISearchTab && (title.isEmpty || item.image == nil) ? UISearchTab(viewControllerProvider: nil) : nil
        let wanted = title.isEmpty ? platform?.title ?? title : title
        if tab.title != wanted { tab.title = wanted }
        tab.image = item.image ?? platform?.image
        if #available(iOS 26.1, tvOS 26.1, *) { tab.selectedImage = item.image == nil ? platform?.selectedImage : item.selectedImage }
        if tab.badgeValue != item.badgeValue { tab.badgeValue = item.badgeValue }
        if #available(iOS 18.4, tvOS 18.4, *), tab.isEnabled != item.isEnabled { tab.isEnabled = item.isEnabled }
        #if os(iOS)
        if tab.isSpringLoaded != springload { tab.isSpringLoaded = springload }
        #endif
        tab.accessibilityIdentifier = item.accessibilityIdentifier
    }

    /// Whether the app's tab bar delegate declines a tap on `controller`'s
    /// tab, asked as UIKit asks it: by its `UITab` on a bar built from them.
    func appDeclinesTab(_ tabs: UITabBarController, _ controller: UIViewController) -> Bool {
        if #available(iOS 18.0, tvOS 18.0, *), let index = tabIndex(of: controller), builtTabs.indices.contains(index), let tab = builtTabs[index] as? UITab {
            return tabProxy?.app?.tabBarController?(tabs, shouldSelectTab: tab) == false
        }
        return tabProxy?.app?.tabBarController?(tabs, shouldSelect: controller) == false
    }

    /// UIKit's `didSelect` for a tap on the tab it shows, which selects
    /// nothing in code, sent through the delegate Exact keeps as a tap sends
    /// it: by `UITab` on a bar built from them.
    func sendReselect(_ tabs: UITabBarController, _ controller: UIViewController) {
        if #available(iOS 18.0, tvOS 18.0, *), let index = tabIndex(of: controller), builtTabs.indices.contains(index), let tab = builtTabs[index] as? UITab {
            return tabProxy?.tabBarController(tabs, didSelectTab: tab, previousTab: tab) ?? ()
        }
        tabProxy?.tabBarController(tabs, didSelect: controller)
    }

    /// The search tab activates its field on selection when its root route's
    /// header field says `autofocus` (LLP 1141.002 D3), and so stands apart
    /// at the bar's trailing end (iOS 26, measured); unsaid, it is a tab
    /// among the others, as UIKit's default is.
    func followSearchTab() {
        #if os(iOS)
        guard #available(iOS 26.0, *), let index = builtSearch, let tab = builtTabs[index] as? UISearchTab,
              let root = (tabSplits[tabPanels[index]]?.list ?? routesStack(index))?.stackRoutes.first as? RouteController else { return }
        // A built root with no field, or one that lost it, is a landing page
        let activates = root.search?.field?.props["autofocus"].map { $0 != "false" } ?? false
        guard tab.automaticallyActivatesSearch != activates else { return }
        tab.automaticallyActivatesSearch = activates
        presenter.session?.log("navigation: the search tab \(activates ? "activates its field when selected" : "is a landing page")")
        #endif
    }

    /// Whether tab `index` has a place in the bar UIKit shows, rather than
    /// a row of More's list: UIKit fills a phone's bar with the first tabs
    /// and More; an iPad's floating bar and sidebar show them all.
    func builtTabInBar(_ index: Int) -> Bool {
        guard let bar = tabController?.tabBar, bar.window != nil, let count = bar.items?.count, count < builtTabs.count else { return true }
        return index < count - 1
    }

    struct TabContainerHandoff {
        let owned: UIViewController
        let retiring: UITabBarController
        let parent: UIViewController
        let root: NodeView
        let heldInMore: Bool
        let offeredSelected: Int
        let unpinnedFreshNavs: [(panel: UInt32, nav: UINavigationController)]
        let term: Int
    }

    func isStillRetiring(_ retiring: UITabBarController?, root: NodeView) -> Bool {
        guard let retiring else { return false }
        return tabController === retiring && self.container === root
    }

    func prepareTabContainerHandoff(natives: any NativeModuleHosting) -> TabContainerHandoff? {
        guard !tabsHatched || (!tabContainerAsked && natives.hasTabHatches && !tabHandoff.asking) else { return nil }
        weak var retiring = tabController
        let installGen = tabHandoff.generation
        let initialNavs = tabPanels.compactMap { tabStacks[$0] }
        var priorItems = retiring.map { Self.collectTabBarItems(initialNavs, in: $0) } ?? []
        tabHandoff.priorItems = priorItems
        if !tabsHatched, let container = retiring {
            tabsHatched = true
            // Drain ObjC autoreleases from `tabs` event 0 before `detachBuiltTabsForHandoff` so
            // accessing `selectedViewController` in the hatch does not falsely keep `UIViewController.tab` alive.
            autoreleasepool { natives.tabsHatch(container, event: 0) }
            guard retiring != nil, tabController === retiring, tabHandoff.generation == installGen else {
                tabHandoff.priorItems = []
                return nil
            }
        }
        guard !tabContainerAsked, natives.hasTabHatches, !tabHandoff.asking,
              presenter.modalHost.routes.isEmpty, !presenter.modalHost.inTransition, presentedNavigations.isEmpty,
              let root = self.container, let tabs = NavigationTabs.of(root, presenter),
              let initialContainer = retiring, let parent = initialContainer.parent else {
            tabHandoff.priorItems = []
            return nil
        }
        let navs = tabPanels.compactMap { tabStacks[$0] }
        Self.mergeTabBarItems(Self.collectTabBarItems(navs, in: initialContainer), into: &priorItems)
        tabHandoff.priorItems = priorItems
        // Capture legacy/selection state and detach `UITab`s in one autoreleasepool so reading
        // `selectedViewController` does not leave Exact's `UITab` autoreleased across `unpinRetainedTabsForHandoff`.
        let snapshot: DeclinedTabSnapshot = autoreleasepool {
            let hasBuiltTabs = !builtTabs.isEmpty
            let legacyOrder = hasBuiltTabs ? nil : initialContainer.viewControllers
            #if os(iOS)
            let legacyCustomizable = hasBuiltTabs ? nil : initialContainer.customizableViewControllers
            let restoreCustomizable = !hasBuiltTabs
            #else
            let legacyCustomizable: [UIViewController]? = nil
            let restoreCustomizable = false
            #endif
            let selected = initialContainer.selectedViewController
            let selectedWasMounted = selected?.viewIfLoaded?.isDescendant(of: initialContainer.view) == true
            let wasInMoreList = more != nil && selected === more
            let preAskRouterTab = routerTab
            let preAskTabItems = tabItems
            let builtState = detachBuiltTabsForHandoff(initialContainer)
            return DeclinedTabSnapshot(
                viewControllers: legacyOrder,
                customizableViewControllers: legacyCustomizable,
                restoreCustomizable: restoreCustomizable,
                selected: selected,
                selectedWasMounted: selectedWasMounted,
                wasInMoreList: wasInMoreList,
                preAskRouterTab: preAskRouterTab,
                preAskTabItems: preAskTabItems,
                builtState: builtState
            )
        }
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            tabHandoff.detachedBuiltSearch = nil
            tabHandoff.priorItems = []
            return nil
        }
        let pinnedReplacements = unpinRetainedTabsForHandoff(expectedGen: installGen)
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            for (_, original, replacement) in pinnedReplacements {
                if let freshNav = replacement as? UINavigationController { release(freshNav) }
                if let origNav = original as? UINavigationController { retireStack(origNav) }
            }
            tabHandoff.detachedBuiltSearch = nil
            tabHandoff.priorItems = []
            return nil
        }
        tabHandoff.replacedPinnedStacks = pinnedReplacements
        if !pinnedReplacements.isEmpty {
            Self.mergeTabBarItems(pinnedReplacements.compactMap { $0.replacement.tabBarItem }, into: &priorItems)
            tabHandoff.priorItems = priorItems
        }
        tabContainerAsked = true
        // The stacks go without Exact's clearance for the rows above the tablist's room (LLP 1083.000 D4), and get none until
        // they have moved; when Exact's container keeps them, the next pass gives it back
        releaseRowStacks()
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            siblings.rowStacksHeld = false
            let replaced = tabHandoff.replacedPinnedStacks
            tabHandoff.replacedPinnedStacks = []
            retireUnpinnedOriginalStacks(replaced)
            tabHandoff.detachedBuiltSearch = nil
            tabHandoff.priorItems = []
            return nil
        }
        // On the legacy `viewControllers` path offer the stacks in place so an untouched decline never disturbs
        // UIKit's bar; on the `UITab` path Exact's `UITab`s were already released above so synchronous `setTabs(...)`
        // adoption never hits UIKit's shared-controller exception.
        let offeredSelected = routerTab
        var owned: UIViewController?
        autoreleasepool {
            owned = askTabContainer(tabs, selected: offeredSelected)
        }
        guard let owned else {
            siblings.rowStacksHeld = false
            if let container = retiring, isStillRetiring(container, root: root), tabHandoff.generation == installGen {
                let replaced = tabHandoff.replacedPinnedStacks
                tabHandoff.replacedPinnedStacks = []
                restoreUnpinnedTabsAfterDecline(replaced, in: container, expectedGen: installGen)
                if isStillRetiring(container, root: root), tabHandoff.generation == installGen {
                    restoreAfterDeclinedTabContainer(container, tabs: tabs, snapshot: snapshot, expectedGen: installGen)
                } else {
                    tabHandoff.detachedBuiltSearch = nil
                }
            } else {
                let replaced = tabHandoff.replacedPinnedStacks
                tabHandoff.replacedPinnedStacks = []
                retireUnpinnedOriginalStacks(replaced)
                tabHandoff.detachedBuiltSearch = nil
            }
            tabHandoff.priorItems = []
            return nil
        }
        tabHandoff.pendingAppContainer = true
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: priorItems)
            return nil
        }
        if let container = retiring {
            let postAskNavs = tabPanels.compactMap { tabStacks[$0] }
            Self.mergeTabBarItems(Self.collectTabBarItems(postAskNavs, in: container), into: &priorItems)
            tabHandoff.priorItems = priorItems
        }
        projectSidebarFooter(nil)
        #if os(iOS)
        // The app's container holds no accessory of Exact's, and the hatch hears the end of Exact's after its last
        // write; no pass claims one there meanwhile, and the block may go back as soon as the row is back home
        tabAccessoryHandingOff = true
        releaseTabAccessory(animated: false, publish: false)
        #endif
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: priorItems)
            return nil
        }
        if let container = retiring, tabsHatched {
            tabsHatched = false
            natives.tabsHatch(container, event: 1)
        }
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: priorItems)
            return nil
        }
        // Release More with Exact's container. The routes UIKit moved into it go first to their tab's own controller,
        // which the app's container now shows; a plain tab More showed is the app's container's already
        let heldInMore = moreTab != nil
        if let more, let tab = moreTab, let own = tabStack(tab) as? UINavigationController {
            setRoutes(more.stackRoutes.compactMap { $0 as? RouteController }, in: own)
        }
        if let more, primaryNavigation === more { primaryNavigation = tabStack(routerTab) as? UINavigationController }
        releaseMore()
        tablistRoot = nil
        tablistOwed = nil
        tablistHidBar = false
        tabBarWishRoute = nil
        tabTint = nil
        guard let container = retiring, isStillRetiring(container, root: root), tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: priorItems)
            return nil
        }
        // Detach Exact's container from the window before clearing its controllers so UIKit
        // delivers balanced disappearance callbacks and any reentrant `didMoveToWindow` retirement runs
        // before ownership transfers to `owned`.
        detachFromParent(container)
        guard isStillRetiring(retiring, root: root), tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: priorItems)
            return nil
        }
        let (term, unpinnedFreshNavs) = retireExactTabControllerForHandoff(container, replacingWith: owned, priorItems: priorItems)
        return TabContainerHandoff(owned: owned, retiring: container, parent: parent, root: root,
                                   heldInMore: heldInMore, offeredSelected: offeredSelected,
                                   unpinnedFreshNavs: unpinnedFreshNavs, term: term)
    }

    func abortTabContainerHandoff(_ natives: any NativeModuleHosting, discarding owned: UIViewController? = nil, items: [UITabBarItem] = []) {
        #if os(iOS)
        tabAccessoryHandingOff = false
        #endif
        siblings.rowStacksHeld = false
        tabHandoff.detachedBuiltSearch = nil
        var protected = items
        Self.mergeTabBarItems(tabHandoff.priorItems, into: &protected)
        tabHandoff.priorItems = []
        if let owned {
            Self.protectTabBarItems(protected, in: owned)
        }
        if !tabHandoff.replacedPinnedStacks.isEmpty {
            let replaced = tabHandoff.replacedPinnedStacks
            tabHandoff.replacedPinnedStacks = []
            retireUnpinnedOriginalStacks(replaced)
        }
        if tabHandoff.pendingAppContainer {
            tabHandoff.pendingAppContainer = false
            if !hasAppTabContainer { natives.tabsHatch(nil, event: 3) }
        }
    }

    func isHeldByExact(_ nav: UIViewController, in container: UITabBarController) -> Bool {
        nav.parent === container || (more != nil && nav.parent === more)
    }

    func detachFromParent(_ nav: UIViewController) {
        // Re-entry while `nav` is already detaching (e.g., `didMoveToWindow` calling `retireTabs`
        // after re-adopting and re-retiring `nav`) flags a bounded follow-up pass on the outer call.
        if tabHandoff.detachingOwner === nav {
            tabHandoff.redetachOwner = true
            return
        }
        guard nav.parent != nil || nav.viewIfLoaded?.superview != nil else { return }
        let previous = tabHandoff.detachingOwner
        let previousRedetach = tabHandoff.redetachOwner
        tabHandoff.detachingOwner = nav
        tabHandoff.redetachOwner = false
        defer {
            tabHandoff.detachingOwner = previous
            tabHandoff.redetachOwner = previousRedetach
        }
        var passes = 0
        repeat {
            tabHandoff.redetachOwner = false
            passes += 1
            let originalParent = nav.parent
            let wasOwner = tabOwner === nav
            let term = tabOwnerTerm
            if originalParent != nil { nav.willMove(toParent: nil) }
            nav.viewIfLoaded?.removeFromSuperview()
            if tabOwner === nav && (!wasOwner || tabOwnerTerm != term) { return }
            if nav.parent === originalParent, nav.parent != nil { nav.removeFromParent() }
        } while tabHandoff.redetachOwner && passes < 4 && tabOwner !== nav
            && (nav.parent != nil || nav.viewIfLoaded?.superview != nil)
    }

    func detachStolenStacks(_ navs: [UIViewController], in container: UITabBarController) {
        presenter.session?.log("hatch: tabContainer took the tabs' stacks but returned no container; Exact's has them back")
        for nav in navs where (nav.parent != nil && !isHeldByExact(nav, in: container))
            || (nav.parent == nil && nav.viewIfLoaded?.superview != nil) {
            detachFromParent(nav)
        }
    }

    func withMutedTabProxy(_ body: () -> Void) {
        let proxy = tabProxy
        let previousMuted = proxy?.muted ?? false
        let previousSuppressed = tabHandoff.suppressingSelection
        proxy?.muted = true
        tabHandoff.suppressingSelection = true
        defer {
            proxy?.muted = previousMuted
            tabHandoff.suppressingSelection = previousSuppressed
        }
        body()
    }

    /// Detach stacks still owned by Exact's retiring tab bar controller before the app's container
    /// mounts, without disturbing stacks or items the app's container already adopted synchronously.
    func retireExactTabControllerForHandoff(_ container: UITabBarController, replacingWith owned: UIViewController,
                                            priorItems: [UITabBarItem]) -> (term: Int, unpinnedFreshNavs: [(panel: UInt32, nav: UINavigationController)]) {
        let navs = tabPanels.compactMap { tabStacks[$0] }
        var items = priorItems
        Self.mergeTabBarItems(Self.collectTabBarItems(navs, in: container), into: &items)
        tabHandoff.priorItems = []
        let replaced = tabHandoff.replacedPinnedStacks
        tabHandoff.replacedPinnedStacks = []
        let unpinnedFreshNavs: [(panel: UInt32, nav: UINavigationController)] = replaced.compactMap {
            guard let freshNav = $0.replacement as? UINavigationController else { return nil }
            return ($0.panel, freshNav)
        }
        tabController = nil
        tabOwner = owned
        tabHandoff.pendingAppContainer = false
        tabHandoff.detachedBuiltSearch = nil
        let term = tabOwnerTerm
        builtTabs = []
        clearExactTabController(container)
        for nav in navs where nav.parent.map({ sequence(first: $0, next: \.parent).contains { $0 === container } }) == true {
            detachFromParent(nav)
        }
        Self.protectTabBarItems(items, of: container, permanentlyCleared: true)
        retireUnpinnedOriginalStacks(replaced, prepareFresh: false)
        return (term, unpinnedFreshNavs)
    }
}

extension TabDelegateProxy {
    /// A tap on a `UITab`, before UIKit selects it: the app's delegate, then
    /// the router (`mayShow`), as `shouldSelect` asks for a controller.
    @available(iOS 18.0, tvOS 18.0, *)
    @objc func tabBarController(_ tabs: UITabBarController, shouldSelectTab tab: UITab) -> Bool {
        guard !muted else { return true }
        if app?.tabBarController?(tabs, shouldSelectTab: tab) == false { return false }
        guard let host, !host.builtTabs.isEmpty, tabs === host.tabController, let controller = host.controller(ofTab: tab) else { return true }
        return host.mayShow(tabs, controller)
    }

    @available(iOS 18.0, tvOS 18.0, *)
    @objc func tabBarController(_ tabs: UITabBarController, didSelectTab tab: UITab, previousTab: UITab?) {
        guard !muted else { return }
        let app = self.app
        if let host, !host.builtTabs.isEmpty, tabs === host.tabController { host.followUIKit(tabs) }
        app?.tabBarController?(tabs, didSelectTab: tab, previousTab: previousTab)
    }

    #if os(iOS)
    /// The sidebar's Edit hid or moved tabs, as More's Edit moves them (`syncNextTurn`).
    @available(iOS 18.0, tvOS 18.0, *)
    @objc func tabBarController(_ tabs: UITabBarController, displayOrderDidChangeFor group: UITabGroup) {
        guard !muted else { return }
        let app = self.app
        host?.syncNextTurn()
        app?.tabBarController?(tabs, displayOrderDidChangeFor: group)
    }

    @available(iOS 18.0, tvOS 18.0, *)
    @objc func tabBarController(_ tabs: UITabBarController, visibilityDidChangeFor changed: [UITab]) {
        guard !muted else { return }
        let app = self.app
        host?.syncNextTurn()
        app?.tabBarController?(tabs, visibilityDidChangeFor: changed)
    }
    #endif
}
#endif
