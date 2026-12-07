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
import UIKit
import ExactKit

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

    /// Whether the tabs as built differ from what the root's tabs now ask
    /// for: the path, or the search tab (`reshape`).
    func builtTabsChanged(_ p: Projection) -> Bool {
        guard tabController != nil, tabOwner === tabController, let tabs = p.tabs else { return false }
        let wanted = buildsTabs(tabs)
        return wanted != !builtTabs.isEmpty || wanted && builtSearch != Self.searchTab(tabs)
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
    /// handoff restores `tabs`-hatch configuration, order, selection, and prominent tab state.
    struct BuiltTabsState {
        let tabs: [Any]
        let selectedIdentifier: String?
        let displayOrder: [String]
        let prominentIdentifier: String?
    }

    struct DeclinedTabSnapshot {
        let viewControllers: [UIViewController]?
        let customizableViewControllers: [UIViewController]?
        weak var selected: UIViewController?
        let selectedWasMounted: Bool
        let wasInMoreList: Bool
        let builtState: BuiltTabsState?
    }

    /// Process-lifetime `UITabBar` used transiently to rebind retired `UITabBarItem`s away from a
    /// deallocating `TabController` without retaining the items (`items` is immediately cleared to `nil`).
    private static let detachedTabBarItemSink = UITabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 49))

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

    static func parkUnadoptedTabBarItems(_ items: [UITabBarItem], owner: UIViewController?) {
        for item in items {
            if let owner, itemAdopted(item, in: owner) { continue }
            detachedTabBarItemSink.items = [item]
            detachedTabBarItemSink.layoutIfNeeded()
            detachedTabBarItemSink.items = nil
        }
    }

    private static func itemAdopted(_ item: UITabBarItem, in owner: UIViewController) -> Bool {
        var pendingControllers = [owner]
        while let vc = pendingControllers.popLast() {
            if let tbc = vc as? UITabBarController {
                if #available(iOS 18.0, tvOS 18.0, *), !tbc.tabs.isEmpty {
                    if tbc.children.contains(where: { $0.tabBarItem === item }) { return true }
                } else if tbc.viewControllers?.contains(where: { $0.tabBarItem === item }) == true {
                    return true
                }
            }
            if let rootView = vc.viewIfLoaded {
                var pendingViews = [rootView]
                while let view = pendingViews.popLast() {
                    if let bar = view as? UITabBar, bar.items?.contains(where: { $0 === item }) == true { return true }
                    pendingViews += view.subviews
                }
            }
            pendingControllers += vc.children
        }
        return false
    }

    /// Restore Exact's tab bar controller after `tabContainer` returned `nil`.
    func restoreAfterDeclinedTabContainer(_ container: UITabBarController, tabs: NavigationTabs, snapshot: DeclinedTabSnapshot) {
        let navs = tabPanels.compactMap { tabStacks[$0] }
        if let builtState = snapshot.builtState {
            restoreBuiltTabs(container, navs, tabs: tabs, state: builtState)
            return
        }
        let order = (snapshot.viewControllers?.count == navs.count ? snapshot.viewControllers : nil) ?? navs
        let selectedDetached = snapshot.selectedWasMounted
            && snapshot.selected?.viewIfLoaded?.isDescendant(of: container.view) != true
        if selectedDetached || container.viewControllers?.count != order.count || navs.contains(where: { !isHeldByExact($0, in: container) }) {
            detachStolenStacks(navs, in: container)
            withMutedTabProxy {
                container.setViewControllers([UIViewController()], animated: false)
                container.setViewControllers(order, animated: false)
                #if os(iOS)
                if let customizable = snapshot.customizableViewControllers {
                    container.customizableViewControllers = customizable
                }
                if order.count > 5 { adoptMore(container.moreNavigationController) }
                if snapshot.wasInMoreList {
                    container.selectedViewController = container.moreNavigationController
                } else if let selected = snapshot.selected, order.contains(where: { $0 === selected }) {
                    container.selectedViewController = selected
                } else if navs.indices.contains(routerTab) {
                    container.selectedViewController = navs[routerTab]
                }
                #else
                if let selected = snapshot.selected, order.contains(where: { $0 === selected }) {
                    container.selectedViewController = selected
                } else if navs.indices.contains(routerTab) {
                    container.selectedViewController = navs[routerTab]
                }
                #endif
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

    /// Release Exact's `UITab`s before calling `askTabContainer` so an app container that calls
    /// `setTabs(...)` synchronously with the offered stacks does not hit UIKit's
    /// "UIViewController cannot be shared between multiple UITab" exception.
    func detachBuiltTabsForHandoff(_ container: UITabBarController) -> BuiltTabsState? {
        guard #available(iOS 18.0, tvOS 18.0, *), !builtTabs.isEmpty else { return nil }
        // Drain Exact's UITab instances inside one pool so UIKit releases each stack's `_tab`
        // association before app code runs `setTabs(...)`.
        return autoreleasepool {
            let existing = builtTabs.compactMap { $0 as? UITab }
            guard !existing.isEmpty else { return nil }
            var prominent: String?
            #if os(iOS)
            if #available(iOS 27.0, *) { prominent = container.prominentTabIdentifier }
            #endif
            let state = BuiltTabsState(
                tabs: existing.map(BuiltTabSnapshot.init),
                selectedIdentifier: container.selectedTab?.identifier,
                displayOrder: container.tabs.map(\.identifier),
                prominentIdentifier: prominent
            )
            UIView.performWithoutAnimation {
                withMutedTabProxy {
                    let placeholder = UITab(title: "", image: nil, identifier: "exact.handoff") { _ in UIViewController() }
                    container.setTabs([placeholder], animated: false)
                    container.selectedTab = placeholder
                    container.setTabs([], animated: false)
                }
            }
            builtTabs = []
            return state
        }
    }

    /// Restore Exact's `UITab`s after `askTabContainer` returned `nil`, preserving any `tabs` hatch
    /// configuration, display order, selection, and prominent tab identifier. Reuses any `UITab`
    /// instance still retained externally so UIKit never sees two `UITab`s share one stack.
    func restoreBuiltTabs(_ container: UITabBarController, _ navs: [UIViewController], tabs: NavigationTabs, state: BuiltTabsState) {
        guard #available(iOS 18.0, tvOS 18.0, *) else { return }
        let stolen = navs.contains { $0.parent != nil || $0.viewIfLoaded?.superview != nil }
        if stolen { detachStolenStacks(navs, in: container) }
        let snapshots = state.tabs.compactMap { $0 as? BuiltTabSnapshot }
        let search = Self.searchTab(tabs)
        let made: [UITab] = zip(tabs.panels, navs).enumerated().map { index, pair in
            let (panel, nav) = pair
            if snapshots.indices.contains(index), let reused = snapshots[index].existing {
                snapshots[index].apply(to: reused)
                return reused
            }
            let tab: UITab = index == search
                ? UISearchTab { _ in nav }
                : UITab(title: "", image: nil, identifier: panel.props["id"] ?? "panel-\(panel.id)") { _ in nav }
            if snapshots.indices.contains(index) {
                snapshots[index].apply(to: tab)
            } else {
                let spring = tabs.tabs.indices.contains(index) && TabFace(tabs.tabs[index]).springload
                #if os(iOS)
                nav.tabBarItem.isSpringLoaded = false
                #endif
                tab.title = nav.title ?? ""
                tab.image = nav.tabBarItem.image
                if #available(iOS 26.1, tvOS 26.1, *) { tab.selectedImage = nav.tabBarItem.selectedImage }
                tab.badgeValue = nav.tabBarItem.badgeValue
                #if os(iOS)
                tab.isSpringLoaded = spring
                #endif
            }
            return tab
        }
        builtTabs = made
        let byID = Dictionary(uniqueKeysWithValues: made.map { ($0.identifier, $0) })
        let ordered = state.displayOrder.compactMap { byID[$0] }
        let finalTabs = ordered.count == made.count ? ordered : made
        UIView.performWithoutAnimation {
            withMutedTabProxy {
                container.setTabs(finalTabs, animated: false)
                if let id = state.selectedIdentifier, let chosen = byID[id] {
                    container.selectedTab = chosen
                } else if made.indices.contains(routerTab) {
                    container.selectedTab = made[routerTab]
                }
                #if os(iOS)
                if #available(iOS 27.0, *) { container.prominentTabIdentifier = state.prominentIdentifier }
                #endif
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
