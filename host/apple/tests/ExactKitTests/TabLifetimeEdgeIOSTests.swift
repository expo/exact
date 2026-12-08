#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation
@testable import ExactNativeViews

/// Regression tests for pre-mount bar removal, collateral/visibility reconciliation priority,
/// warm-install displaced items, 6-tab More scratch-bar recovery, and search-tab ID collisions.
final class TabLifetimeEdgeIOSTests: XCTestCase {
    private var window: UIWindow?
    private var sessions: [ExactSession] = []
    private var wasAnimationsEnabled = true

    override func setUp() {
        super.setUp()
        wasAnimationsEnabled = UIView.areAnimationsEnabled
        UIView.setAnimationsEnabled(false)
    }

    override func tearDown() {
        for session in sessions { session.destroy() }
        sessions = []
        window?.isHidden = true
        window?.rootViewController = nil
        window?.windowScene = nil
        window = nil
        NativeViews.uninstallTable()
        UIView.setAnimationsEnabled(wasAnimationsEnabled)
        super.tearDown()
    }

    private func bootLaunch(_ key: String, label: String, natives: TabContainerStub,
                            connected: Bool = false,
                            size: CGSize = CGSize(width: 402, height: 874)) throws -> (ExactSession, UIWindow) {
        let env = ProcessInfo.processInfo.environment
        let plan = try Data(contentsOf: URL(fileURLWithPath: try XCTUnwrap(env[key], "build.mjs --test --ios compiles \(key)")))
        if connected { natives.connect() }
        let previousMake = NativeModuleLink.make
        NativeModuleLink.make = { natives }
        let session = ExactApp.shared.makeSession(label: label)
        NativeModuleLink.make = previousMake
        sessions.append(session)
        let view = ExactView(session: session)
        let host = UIViewController()
        let scene = hostedWindowScene()
        let frame = CGRect(origin: .zero, size: size)
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: frame)
        window.frame = frame
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        self.window?.isHidden = true
        self.window?.rootViewController = nil
        self.window?.windowScene = nil
        self.window = window
        XCTAssertNil(session.boot(plan: plan, size: frame.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        let navigation = session.presenter.navigationHost
        waitFor("\(key): Exact tab owner mounted") {
            navigation.tabOwner?.viewIfLoaded?.window != nil
        }
        return (session, window)
    }

    private func renderedLabels(in view: UIView) -> [String] {
        ((view as? UILabel)?.text.map { [$0] } ?? []) + view.subviews.flatMap(renderedLabels)
    }

    func testAcceptedPreloadedBarRemovedInDidMoveToParentKeepsItemCrashFree() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "pre-mount bar removal under MallocScribble requires a hosted window scene")
        }
        for warm in [false, true] {
            if !warm, #unavailable(iOS 18.0) { continue }
            let stub = TabContainerStub()
            weak var deadBar: UITabBar?
            var capturedItem: UITabBarItem?
            let makeOwner: ([UIViewController]) -> UIViewController? = { stacks in
                let item = stacks[0].tabBarItem!
                capturedItem = item
                let owner = PreloadedBarRemovingOwner()
                let bar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
                deadBar = bar
                owner.barToRemoveOnDidMove = bar
                owner.view.addSubview(bar)
                bar.items = [item]
                bar.layoutIfNeeded()
                return owner
            }
            if warm { stub.makeContainer = makeOwner }
            let session: ExactSession = try autoreleasepool {
                let (s, _) = try bootLaunch(
                    warm ? "EXACT_FIXTURE_PLAN" : "EXACT_SEARCH_TAB_FORMS_PLAN",
                    label: warm ? "warm-premount-bar-remove" : "cold-premount-bar-remove",
                    natives: stub,
                    connected: warm
                )
                return s
            }
            if !warm {
                stub.makeContainer = makeOwner
                autoreleasepool { stub.connect() }
            }
            XCTAssertTrue(session.presenter.navigationHost.tabOwner is PreloadedBarRemovingOwner)
            waitFor("pre-mount accepted bar released during didMove(toParent:) (warm=\(warm))") { deadBar == nil }
            let held = try XCTUnwrap(capturedItem)
            held.badgeValue = "93"
            held.title = "AfterDidMove"
            XCTAssertEqual(held.title, "AfterDidMove")
            XCTAssertEqual(held.badgeValue, "93")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testReconcileCollateralItemAndHiddenSiblingPreserveVisibleWindowBar() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "reconcile visibility priority requires a hosted window scene")
        }
        let frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let win = UIWindow(windowScene: scene)
        win.frame = frame
        let root = UIViewController()
        win.rootViewController = root
        win.makeKeyAndVisible()
        defer {
            win.isHidden = true
            win.rootViewController = nil
            win.windowScene = nil
        }

        // 1. Dying bar [A], offscreen bar [A, B], visible window bar [B]:
        // reclaiming A onto offscreen bar must not leave B hijacked or unguarded on offscreen bar.
        do {
            let itemA = UITabBarItem(title: "InitA", image: nil, tag: 1)
            let itemB = UITabBarItem(title: "InitB", image: nil, tag: 2)
            let visibleBar = UITabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
            root.view.addSubview(visibleBar)
            visibleBar.items = [itemB]
            visibleBar.layoutIfNeeded()
            var offscreenBar: UITabBar? = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
            weak let weakOffscreen = offscreenBar
            offscreenBar?.items = [itemA, itemB]
            offscreenBar?.layoutIfNeeded()
            NavigationHost.protectTabBarItems([itemA], bar: try XCTUnwrap(offscreenBar))
            visibleBar.setItems(nil, animated: false)
            visibleBar.setItems([itemB], animated: false)
            visibleBar.layoutIfNeeded()

            weak var weakDying: UITabBar?
            autoreleasepool {
                let dying = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
                weakDying = dying
                dying.items = [itemA]
                dying.layoutIfNeeded()
                NavigationHost.protectTabBarItems([itemA], bar: dying)
            }
            waitFor("dying bar deallocated") { weakDying == nil }
            itemB.title = "VisibleWins"
            itemB.badgeValue = "88"
            visibleBar.setNeedsLayout()
            visibleBar.layoutIfNeeded()
            let labels = renderedLabels(in: visibleBar)
            XCTAssertTrue(labels.contains("VisibleWins"), "collateral item B must stay live on visible window bar (\(labels))")
            XCTAssertTrue(labels.contains("88"), "collateral item B badge must render on visible window bar (\(labels))")

            autoreleasepool { offscreenBar = nil }
            waitFor("offscreen bar deallocated") { weakOffscreen == nil }
            itemA.title = "SafeA"
            itemB.title = "StillVisibleB"
            visibleBar.setNeedsLayout()
            visibleBar.layoutIfNeeded()
            XCTAssertTrue(renderedLabels(in: visibleBar).contains("StillVisibleB"))
            visibleBar.removeFromSuperview()
        }

        // 2. Hidden sibling bar vs visible sibling bar on the same window sharing item C:
        // visible bar must win live updates regardless of subview order.
        do {
            let itemC = UITabBarItem(title: "InitC", image: nil, tag: 3)
            let visibleBar = UITabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
            let hiddenHost = UIView(frame: CGRect(x: 0, y: 160, width: 390, height: 58))
            hiddenHost.isHidden = true
            let hiddenBar = UITabBar(frame: hiddenHost.bounds)
            hiddenHost.addSubview(hiddenBar)
            // Add visible BEFORE hidden so naive subview order visits hidden last.
            root.view.addSubview(visibleBar)
            root.view.addSubview(hiddenHost)
            hiddenBar.items = [itemC]
            hiddenBar.layoutIfNeeded()
            visibleBar.items = [itemC]
            visibleBar.layoutIfNeeded()

            weak var weakDying: UITabBar?
            autoreleasepool {
                let dying = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
                weakDying = dying
                dying.items = [itemC]
                dying.layoutIfNeeded()
                NavigationHost.protectTabBarItems([itemC], bar: dying)
            }
            waitFor("dying bar C deallocated") { weakDying == nil }
            itemC.title = "VisibleSibling"
            itemC.badgeValue = "55"
            visibleBar.setNeedsLayout()
            visibleBar.layoutIfNeeded()
            let labels = renderedLabels(in: visibleBar)
            XCTAssertTrue(labels.contains("VisibleSibling"), "visible sibling must outrank hidden ancestor bar (\(labels))")
            XCTAssertTrue(labels.contains("55"), "visible sibling badge must render (\(labels))")
            visibleBar.removeFromSuperview()
            hiddenHost.removeFromSuperview()
        }
    }

    func testWarmInstallDeclineDisplacedItemInLiveWindowBarKeepsLiveUpdates() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "warm install decline displaced bar requires a hosted window scene")
        }
        let externalWindow = UIWindow(windowScene: scene)
        externalWindow.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let extRoot = UIViewController()
        externalWindow.rootViewController = extRoot
        externalWindow.makeKeyAndVisible()
        let externalBar = UITabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
        extRoot.view.addSubview(externalBar)
        defer {
            externalBar.removeFromSuperview()
            externalWindow.isHidden = true
            externalWindow.rootViewController = nil
            externalWindow.windowScene = nil
        }

        let stub = TabContainerStub()
        var displaced: UITabBarItem?
        stub.makeContainer = { stacks in
            let original = stacks[0].tabBarItem!
            displaced = original
            stacks[0].tabBarItem = UITabBarItem(title: "WarmFresh", image: nil, tag: 45)
            externalBar.items = [original]
            externalBar.layoutIfNeeded()
            return nil
        }
        let (_, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "warm-decline-displaced", natives: stub, connected: true)
        let held = try XCTUnwrap(displaced)
        held.title = "Outside"
        held.badgeValue = "96"
        externalBar.setNeedsLayout()
        externalBar.layoutIfNeeded()
        let labels = renderedLabels(in: externalBar)
        XCTAssertTrue(labels.contains("Outside"), "warm decline must keep displaced item live on external bar (\(labels))")
        XCTAssertTrue(labels.contains("96"), "warm decline must keep displaced item badge live (\(labels))")
        stub.makeContainer = nil
    }

    func testSixTabLegacyMoreItemSurvivesScratchBarDeclineAndDyingSiblingBarWithZeroWindowLeaves() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "6-tab More scratch-bar recovery requires a hosted window scene")
        }
        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "more-scratch-decline", natives: stub)
        let nav = session.presenter.navigationHost
        let tabs = try XCTUnwrap(nav.tabController)
        let selected = try XCTUnwrap(tabs.selectedViewController)
        let moreItem = try XCTUnwrap(tabs.moreNavigationController.tabBarItem)
        var leaveCount = 0
        let probe = EdgeWindowLeaveProbe()
        probe.onLeave = { leaveCount += 1 }
        selected.view.addSubview(probe)

        var scratchReleased = false
        stub.makeContainer = { _ in
            weak var weakScratch: UITabBar?
            autoreleasepool {
                let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
                weakScratch = scratch
                scratch.items = [moreItem]
                scratch.layoutIfNeeded()
            }
            scratchReleased = weakScratch == nil
            return nil
        }
        stub.connect()
        XCTAssertTrue(scratchReleased)
        XCTAssertEqual(leaveCount, 0, "untouched 6-tab decline must keep zero window leaves")
        XCTAssertTrue(tabs.moreNavigationController.tabBarItem === moreItem, "More tabBarItem object identity preserved")
        XCTAssertTrue(tabs.tabBar.items?.contains { $0 === moreItem } == true)
        moreItem.badgeValue = "97"
        moreItem.badgeColor = .systemRed
        tabs.tabBar.setNeedsLayout()
        tabs.tabBar.layoutIfNeeded()
        let labelsAfterDecline = renderedLabels(in: tabs.tabBar)
        XCTAssertTrue(labelsAfterDecline.contains("97"), "More badge must render after scratch-bar decline (\(labelsAfterDecline))")

        // A second guarded bar holding moreItem deallocating must also keep More live on tabs.tabBar.
        weak var weakSibling: UITabBar?
        autoreleasepool {
            let sibling = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
            weakSibling = sibling
            sibling.items = [moreItem]
            sibling.layoutIfNeeded()
            NavigationHost.protectTabBarItems([moreItem], bar: sibling)
        }
        waitFor("sibling More bar deallocated") { weakSibling == nil }
        moreItem.badgeValue = "44"
        tabs.tabBar.setNeedsLayout()
        tabs.tabBar.layoutIfNeeded()
        let labelsAfterSibling = renderedLabels(in: tabs.tabBar)
        XCTAssertTrue(labelsAfterSibling.contains("44"), "More badge must render after sibling guarded bar deallocates (\(labelsAfterSibling))")
        probe.removeFromSuperview()
        stub.makeContainer = nil
    }

    func testSearchTabIdentifierCollisionDisambiguatesOrdinaryPanelInMakeTabsAndRestoreBuiltTabs() throws {
        guard #available(iOS 18.0, *) else { return }
        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "search-id-collision", natives: stub)
        let nav = session.presenter.navigationHost
        let root = try XCTUnwrap(nav.container)
        let tabsModel = try XCTUnwrap(NavigationTabs.of(root, session.presenter))
        let searchIndex = try XCTUnwrap(NavigationHost.searchTab(tabsModel))
        let ordinaryIndex = try XCTUnwrap(tabsModel.panels.indices.first { $0 != searchIndex })
        let searchID = UISearchTab(viewControllerProvider: nil).identifier
        tabsModel.panels[ordinaryIndex].props["id"] = searchID

        // 1. Direct makeTabs construction must reserve UISearchTab's identifier before ordinary panels
        // AND retaining only the UISearchTab must not keep sibling UIViewControllers alive.
        weak var weakSibling: UIViewController?
        var retainedSearchTab: UITab?
        autoreleasepool {
            let vcs = tabsModel.panels.map { _ in UIViewController() }
            weakSibling = vcs[ordinaryIndex]
            let built = nav.makeTabs(vcs, tabsModel)
            XCTAssertEqual(Set(built.map(\.identifier)).count, built.count,
                           "makeTabs must never emit duplicate UITab identifiers (\(built.map(\.identifier)))")
            XCTAssertTrue(built[searchIndex] is UISearchTab)
            XCTAssertEqual(built[searchIndex].identifier, searchID)
            XCTAssertNotEqual(built[ordinaryIndex].identifier, searchID)
            retainedSearchTab = built[searchIndex]
        }
        XCTAssertNil(weakSibling, "retaining only UISearchTab must not retain unrelated sibling controllers")
        withExtendedLifetime(retainedSearchTab) {}

        // 2. Rebuild tabs with the colliding panel ID before cold decline so restoreBuiltTabs actually
        // exercises disambiguation around UISearchTab's fixed identifier.
        nav.retireTabs()
        nav.resync()
        waitFor("rebuilt tabs after colliding panel ID") { nav.tabController?.viewIfLoaded?.window != nil }
        stub.makeContainer = { _ in nil }
        stub.connect()
        let tbc = try XCTUnwrap(nav.tabController)
        XCTAssertEqual(Set(tbc.tabs.map(\.identifier)).count, tbc.tabs.count,
                       "restoreBuiltTabs must keep all UITab identifiers unique (\(tbc.tabs.map(\.identifier)))")
        XCTAssertNotEqual(tbc.tabs[ordinaryIndex].identifier, searchID)
        XCTAssertTrue(tbc.tab(forIdentifier: searchID) === tbc.tabs[searchIndex],
                      "tab(forIdentifier:) for search ID must resolve to the UISearchTab")
        stub.makeContainer = nil
    }

    func testLazyAcceptedContainerCreatingBarInViewDidLoadAndRemovingInDidMoveKeepsItemCrashFree() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "lazy accepted container bar removal requires a hosted window scene")
        }
        for warm in [false, true] {
            if !warm, #unavailable(iOS 18.0) { continue }
            let stub = TabContainerStub()
            weak var deadBar: UITabBar?
            var capturedItem: UITabBarItem?
            let makeOwner: ([UIViewController]) -> UIViewController? = { stacks in
                let item = stacks[0].tabBarItem!
                capturedItem = item
                let owner = LazyViewDidLoadBarOwner(item: item) { bar in deadBar = bar }
                XCTAssertNil(owner.viewIfLoaded, "lazy accepted owner must not have loaded view at return")
                return owner
            }
            if warm { stub.makeContainer = makeOwner }
            let session: ExactSession = try autoreleasepool {
                let (s, _) = try bootLaunch(
                    warm ? "EXACT_FIXTURE_PLAN" : "EXACT_SEARCH_TAB_FORMS_PLAN",
                    label: warm ? "warm-lazy-vdl-bar" : "cold-lazy-vdl-bar",
                    natives: stub,
                    connected: warm
                )
                return s
            }
            if !warm {
                stub.makeContainer = makeOwner
                autoreleasepool { stub.connect() }
            }
            XCTAssertTrue(session.presenter.navigationHost.tabOwner is LazyViewDidLoadBarOwner)
            waitFor("lazy viewDidLoad bar released during didMove(toParent:) (warm=\(warm))") { deadBar == nil }
            let held = try XCTUnwrap(capturedItem)
            held.badgeValue = "91"
            held.title = "AfterLazyRemove"
            XCTAssertEqual(held.title, "AfterLazyRemove")
            XCTAssertEqual(held.badgeValue, "91")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDeclineHiddenExternalBarWithDisplacedAndActiveSiblingPreservesExactBarUpdates() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "hidden external bar collateral active item test requires a hosted window scene")
        }
        let externalWindow = UIWindow(windowScene: scene)
        externalWindow.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let extRoot = UIViewController()
        externalWindow.rootViewController = extRoot
        externalWindow.makeKeyAndVisible()
        defer {
            externalWindow.isHidden = true
            externalWindow.rootViewController = nil
            externalWindow.windowScene = nil
        }

        for warm in [false, true] {
            let hiddenBar = UITabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
            hiddenBar.isHidden = true
            extRoot.view.addSubview(hiddenBar)
            let stub = TabContainerStub()
            var activeSibling: UITabBarItem?
            let decline: ([UIViewController]) -> UIViewController? = { stacks in
                let displaced = stacks[0].tabBarItem!
                let sibling = stacks[1].tabBarItem!
                activeSibling = sibling
                stacks[0].tabBarItem = UITabBarItem(title: "Fresh0", image: nil, tag: 61)
                hiddenBar.items = [displaced, sibling]
                hiddenBar.layoutIfNeeded()
                return nil
            }
            if warm { stub.makeContainer = decline }
            let (session, _) = try bootLaunch(
                "EXACT_FIXTURE_PLAN",
                label: warm ? "warm-hidden-collateral" : "cold-hidden-collateral",
                natives: stub,
                connected: warm
            )
            if !warm {
                stub.makeContainer = decline
                stub.connect()
            }
            let tabs = try XCTUnwrap(session.presenter.navigationHost.tabController)
            let sibling = try XCTUnwrap(activeSibling)
            sibling.badgeValue = "94"
            tabs.tabBar.setNeedsLayout()
            tabs.tabBar.layoutIfNeeded()
            let labels = renderedLabels(in: tabs.tabBar)
            XCTAssertTrue(labels.contains("94"),
                          "Exact tabBar must keep live badge updates for active sibling after hidden bar reset (warm=\(warm), labels=\(labels))")
            hiddenBar.removeFromSuperview()
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testSixTabLegacyForcedRemountDeclinePreservesMoreTabBarItemIdentityAndBadge() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "6-tab forced remount More recovery requires a hosted window scene")
        }
        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "more-forced-remount", natives: stub)
        let nav = session.presenter.navigationHost
        let tabs = try XCTUnwrap(nav.tabController)
        let moreItem = try XCTUnwrap(tabs.moreNavigationController.tabBarItem)
        moreItem.badgeValue = "9"
        stub.makeContainer = { stacks in
            autoreleasepool {
                let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
                scratch.items = [moreItem]
                scratch.layoutIfNeeded()
            }
            // Force the remount branch in restoreAfterDeclinedTabContainer.
            stacks[0].view.removeFromSuperview()
            return nil
        }
        stub.connect()
        XCTAssertTrue(tabs.moreNavigationController.tabBarItem === moreItem,
                      "forced remount must preserve moreNavigationController.tabBarItem identity")
        XCTAssertEqual(tabs.moreNavigationController.tabBarItem?.badgeValue, "9")
        moreItem.badgeValue = "44"
        tabs.tabBar.setNeedsLayout()
        tabs.tabBar.layoutIfNeeded()
        let labels = renderedLabels(in: tabs.tabBar)
        XCTAssertTrue(labels.contains("44"),
                      "More item must continue rendering live badge updates after forced remount (\(labels))")
        stub.makeContainer = nil
    }

    func testWarmDeclineBarCallbackRetiringTabsOrDestroyingSessionDoesNotPublishStaleOwner() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "warm decline stale-publication test requires a hosted window scene")
        }
        let externalWindow = UIWindow(windowScene: scene)
        externalWindow.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let extRoot = UIViewController()
        externalWindow.rootViewController = extRoot
        externalWindow.makeKeyAndVisible()
        defer {
            externalWindow.isHidden = true
            externalWindow.rootViewController = nil
            externalWindow.windowScene = nil
        }
        for destroySession in [false, true] {
            let stub = TabContainerStub()
            let (session, _) = try bootLaunch(
                "EXACT_FIXTURE_PLAN",
                label: destroySession ? "warm-decline-destroy" : "warm-decline-retire",
                natives: stub,
                connected: true
            )
            let nav = session.presenter.navigationHost
            // Retire settled tabs before arming the warm decline callback so a single resync exercises installTabs.
            nav.retireTabs()
            var builtEvents: [(panels: Int, controllerNil: Bool)] = []
            stub.onTabs = { _, event in
                if event == 0 {
                    builtEvents.append((nav.tabPanels.count, nav.tabController == nil))
                }
            }
            var triggered = false
            var offerCount = 0
            var sawCleanAbortBeforeRetry = false
            let extBar = CallbackTabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
            extRoot.view.addSubview(extBar)
            extBar.onSetItemsNil = { [weak session] in
                // Re-entry from our own retireTabs/destroy is ignored once triggered.
                guard !triggered else { return }
                triggered = true
                if destroySession {
                    session?.destroy()
                } else {
                    session?.presenter.navigationHost.retireTabs()
                }
            }
            stub.makeContainer = { stacks in
                offerCount += 1
                if offerCount == 1 {
                    let displaced = stacks[0].tabBarItem!
                    stacks[0].tabBarItem = UITabBarItem(title: "Fresh0", image: nil, tag: 71)
                    extBar.items = [displaced]
                    extBar.layoutIfNeeded()
                } else {
                    sawCleanAbortBeforeRetry = nav.tabController == nil && nav.tabOwner == nil && builtEvents.isEmpty
                }
                return nil
            }
            nav.resync()
            XCTAssertTrue(triggered, "external bar setItems(nil) callback must have fired (destroy=\(destroySession))")
            XCTAssertFalse(builtEvents.contains { $0.panels == 0 },
                           "warm decline must never emit tabs event 0 with zero registered panels (destroy=\(destroySession), events=\(builtEvents))")
            if destroySession {
                XCTAssertEqual(offerCount, 1)
                XCTAssertNil(nav.tabController, "destroyed warm decline must not publish tabController")
                XCTAssertNil(nav.tabOwner, "destroyed warm decline must not publish tabOwner")
                XCTAssertTrue(builtEvents.isEmpty, "destroyed warm decline must not emit tabs event 0")
            } else if offerCount == 1 {
                XCTAssertNil(nav.tabController, "retired warm decline must not publish tabController")
                XCTAssertNil(nav.tabOwner, "retired warm decline must not publish tabOwner")
                XCTAssertTrue(builtEvents.isEmpty, "retired warm decline must not emit tabs event 0")
            } else {
                XCTAssertTrue(sawCleanAbortBeforeRetry,
                              "retired first warm decline must abort cleanly without publishing before heldSync retry")
            }
            stub.makeContainer = nil
            extBar.onSetItemsNil = nil
            extBar.removeFromSuperview()
            if !destroySession { session.destroy() }
            sessions.removeAll { $0 === session }
        }
    }

    func testSixTabLegacyTemporaryAdoptingDeclinePreservesMoreTabBarItemIdentityAndBadge() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "6-tab temporary-adopt decline requires a hosted window scene")
        }
        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "more-temp-adopt", natives: stub)
        let nav = session.presenter.navigationHost
        let tabs = try XCTUnwrap(nav.tabController)
        let moreItem = try XCTUnwrap(tabs.moreNavigationController.tabBarItem)
        moreItem.badgeValue = "12"
        stub.makeContainer = { stacks in
            autoreleasepool {
                let temp = UITabBarController()
                temp.setViewControllers(stacks, animated: false)
                temp.tabBar.layoutIfNeeded()
            }
            return nil
        }
        stub.connect()
        XCTAssertEqual(tabs.viewControllers?.count, 6)
        XCTAssertTrue(tabs.moreNavigationController.tabBarItem === moreItem,
                      "temporary-adopt 6-tab decline must preserve original moreNavigationController.tabBarItem")
        XCTAssertEqual(tabs.moreNavigationController.tabBarItem?.badgeValue, "12")
        moreItem.badgeValue = "55"
        tabs.tabBar.setNeedsLayout()
        tabs.tabBar.layoutIfNeeded()
        let labels = renderedLabels(in: tabs.tabBar)
        XCTAssertTrue(labels.contains("55"),
                      "preserved More item must continue rendering live badge updates (\(labels))")
        stub.makeContainer = nil
    }

    func testSixTabLegacyAcceptedColdLaunchPreservesDestinationMoreItemIdentityAndBadge() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "6-tab accepted cold launch More test requires a hosted window scene")
        }
        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "more-accepted-cold", natives: stub)
        var destController: UITabBarController?
        var destMoreItem: UITabBarItem?
        stub.makeContainer = { stacks in
            let dest = UITabBarController()
            dest.setViewControllers(stacks, animated: false)
            let more = dest.moreNavigationController.tabBarItem!
            more.badgeValue = "7"
            destController = dest
            destMoreItem = more
            return dest
        }
        stub.connect()
        let dest = try XCTUnwrap(destController)
        let more = try XCTUnwrap(destMoreItem)
        XCTAssertTrue(session.presenter.navigationHost.tabOwner === dest)
        XCTAssertTrue(dest.moreNavigationController.tabBarItem === more,
                      "rebindAdoptedTabBarControllers must preserve destination moreNavigationController.tabBarItem identity")
        XCTAssertEqual(dest.moreNavigationController.tabBarItem?.badgeValue, "7")
        more.badgeValue = "88"
        dest.tabBar.setNeedsLayout()
        dest.tabBar.layoutIfNeeded()
        let labels = renderedLabels(in: dest.tabBar)
        XCTAssertTrue(labels.contains("88"),
                      "destination More item must continue rendering live badge updates after handoff (\(labels))")
        stub.makeContainer = nil
    }

    func testAcceptedContainerRetiringTabsInViewDidLoadBeforeBuildingBarKeepsItemCrashFree() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "accepted container retire-before-bar test requires a hosted window scene")
        }
        for warm in [false, true] {
            if !warm, #unavailable(iOS 18.0) { continue }
            let stub = TabContainerStub()
            weak var hostSession: ExactSession?
            weak var deadBar: UITabBar?
            var capturedItem: UITabBarItem?
            let makeOwner: ([UIViewController]) -> UIViewController? = { stacks in
                let item = stacks[0].tabBarItem!
                capturedItem = item
                return RetireThenBuildBarOwner(
                    item: item,
                    onRetire: { hostSession?.presenter.navigationHost.retireTabs() },
                    onBarCreated: { bar in deadBar = bar }
                )
            }
            if warm { stub.makeContainer = makeOwner }
            let session: ExactSession = try autoreleasepool {
                let (s, _) = try bootLaunch(
                    warm ? "EXACT_FIXTURE_PLAN" : "EXACT_SEARCH_TAB_FORMS_PLAN",
                    label: warm ? "warm-retire-then-bar" : "cold-retire-then-bar",
                    natives: stub,
                    connected: false
                )
                return s
            }
            hostSession = session
            if warm {
                session.presenter.navigationHost.retireTabs()
                autoreleasepool {
                    stub.connect()
                    session.presenter.navigationHost.resync()
                }
            } else {
                stub.makeContainer = makeOwner
                autoreleasepool { stub.connect() }
            }
            waitFor("retire-then-build bar deallocated (warm=\(warm))") { deadBar == nil }
            let held = try XCTUnwrap(capturedItem)
            held.badgeValue = "77"
            held.title = "AfterRetireMount"
            XCTAssertEqual(held.title, "AfterRetireMount")
            XCTAssertEqual(held.badgeValue, "77")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    @available(iOS 18.0, *)
    func testColdUITabHandoffPreservesLiveUpdatesOnSurvivingExternalWindowBar() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "external window bar preservation requires a hosted window scene")
        }
        let externalWindow = UIWindow(windowScene: scene)
        externalWindow.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let extRoot = UIViewController()
        externalWindow.rootViewController = extRoot
        externalWindow.makeKeyAndVisible()
        let extBar = UITabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
        extRoot.view.addSubview(extBar)
        defer {
            extBar.removeFromSuperview()
            externalWindow.isHidden = true
            externalWindow.rootViewController = nil
            externalWindow.windowScene = nil
        }

        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "uitab-ext-bar-live", natives: stub)
        let nav = session.presenter.navigationHost
        var mirroredItem: UITabBarItem?
        stub.onTabs = { _, event in
            guard event == 0, let firstPanel = nav.tabPanels.first,
                  let item = nav.tabStacks[firstPanel]?.tabBarItem else { return }
            mirroredItem = item
            extBar.items = [item]
            extBar.layoutIfNeeded()
        }
        stub.makeContainer = { _ in UIViewController() }
        stub.connect()
        XCTAssertTrue(session.presenter.navigationHost.hasAppTabContainer)
        let item = try XCTUnwrap(mirroredItem)
        item.title = "LiveExt"
        item.badgeValue = "63"
        extBar.setNeedsLayout()
        extBar.layoutIfNeeded()
        let labels = renderedLabels(in: extBar)
        XCTAssertTrue(labels.contains("LiveExt") && labels.contains("63"),
                      "pre-offer UITab reconciliation must preserve live updates on surviving external window bar (\(labels))")
        stub.makeContainer = nil
    }

    func testRebindAdoptedTabBarControllerDoesNotOverwriteReacceptedSuccessor() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "legacy rebind successor test requires a hosted window scene")
        }
        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "rebind-reaccept-same-tbc", natives: stub)
        let nav = session.presenter.navigationHost
        let dest = PlaceholderCallbackTabBarController()
        var initialStacks: [UIViewController] = []
        var successorStacks: [UIViewController] = []
        var offerCount = 0
        var placeholderFired = false
        dest.onPlaceholderSetViewControllers = { [weak nav] in
            guard !placeholderFired else { return }
            placeholderFired = true
            nav?.retireTabs()
            nav?.resync()
        }
        stub.makeContainer = { stacks in
            offerCount += 1
            if offerCount == 1 {
                initialStacks = stacks
            } else {
                successorStacks = stacks
            }
            dest.setViewControllers(stacks, animated: false)
            return dest
        }
        stub.connect()
        XCTAssertTrue(placeholderFired, "placeholder setViewControllers callback must have fired")
        XCTAssertEqual(offerCount, 2, "resync during placeholder callback must deliver successor offer")
        XCTAssertEqual(initialStacks.count, 2)
        XCTAssertEqual(successorStacks.count, 2)
        XCTAssertTrue(nav.tabOwner === dest, "tabOwner must point to the reaccepted destination controller")
        let finalVCs = dest.viewControllers ?? []
        XCTAssertEqual(finalVCs.count, successorStacks.count)
        for (actual, expected) in zip(finalVCs, successorStacks) {
            XCTAssertTrue(actual === expected, "outer rebind must not restore retired stacks over reaccepted successor")
        }
        for (actual, retired) in zip(finalVCs, initialStacks) {
            XCTAssertFalse(actual === retired, "retired stacks must not overwrite successor viewControllers")
        }
        successorStacks[0].tabBarItem.title = "FreshLive"
        successorStacks[0].tabBarItem.badgeValue = "88"
        dest.tabBar.setNeedsLayout()
        dest.tabBar.layoutIfNeeded()
        let labels = renderedLabels(in: dest.tabBar)
        XCTAssertTrue(labels.contains("FreshLive") && labels.contains("88"),
                      "successor stacks must retain live tabBarItem updates (\(labels))")
        dest.onPlaceholderSetViewControllers = nil
        stub.makeContainer = nil
    }

    func testReconcileRetiredTabBarItemsPreservesSynchronousExternalBarReplacement() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "external bar callback replacement test requires a hosted window scene")
        }
        let externalWindow = UIWindow(windowScene: scene)
        externalWindow.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let extRoot = UIViewController()
        externalWindow.rootViewController = extRoot
        externalWindow.makeKeyAndVisible()
        let extBar = CallbackTabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
        extRoot.view.addSubview(extBar)
        defer {
            extBar.onSetItemsNil = nil
            extBar.removeFromSuperview()
            externalWindow.isHidden = true
            externalWindow.rootViewController = nil
            externalWindow.windowScene = nil
        }

        let stub = TabContainerStub()
        let (session, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "reconcile-ext-bar-replace", natives: stub)
        let replacement = UITabBarItem(title: "KeepMe", image: nil, tag: 91)
        var displacedItem: UITabBarItem?
        var callbackFired = false
        extBar.onSetItemsNil = { [weak session, weak extBar] in
            guard !callbackFired, let extBar else { return }
            callbackFired = true
            session?.destroy()
            extBar.setItems([replacement], animated: false)
            extBar.selectedItem = replacement
            extBar.layoutIfNeeded()
        }
        stub.makeContainer = { stacks in
            let displaced = stacks[0].tabBarItem!
            displacedItem = displaced
            stacks[0].tabBarItem = UITabBarItem(title: "Fresh0", image: nil, tag: 92)
            extBar.items = [displaced]
            extBar.selectedItem = displaced
            extBar.layoutIfNeeded()
            return nil
        }
        stub.connect()
        XCTAssertTrue(callbackFired, "external bar setItems(nil) callback must have fired")
        XCTAssertEqual(extBar.items?.count, 1)
        XCTAssertTrue(extBar.items?.first === replacement, "reconcile must not overwrite replacement items installed during setItems(nil)")
        XCTAssertTrue(extBar.selectedItem === replacement, "reconcile must not overwrite replacement selection installed during setItems(nil)")
        let displaced = try XCTUnwrap(displacedItem)
        displaced.title = "AfterUnreclaimed"
        displaced.badgeValue = "4"
        replacement.title = "StillLive"
        replacement.badgeValue = "5"
        extBar.setNeedsLayout()
        extBar.layoutIfNeeded()
        let labels = renderedLabels(in: extBar)
        XCTAssertTrue(labels.contains("StillLive") && labels.contains("5"),
                      "replacement item must stay live on surviving external bar (\(labels))")
        stub.makeContainer = nil
    }

    @available(iOS 18.0, *)
    func testUITabDeclinesPreserveLiveUpdatesOnSurvivingExternalWindowBar() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "external window bar preservation requires a hosted window scene")
        }
        let externalWindow = UIWindow(windowScene: scene)
        externalWindow.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let extRoot = UIViewController()
        externalWindow.rootViewController = extRoot
        externalWindow.makeKeyAndVisible()
        defer {
            externalWindow.isHidden = true
            externalWindow.rootViewController = nil
            externalWindow.windowScene = nil
        }

        enum Variant: CaseIterable { case coldPlain, coldRetainedUITab, warm }
        for variant in Variant.allCases {
            let extBar = UITabBar(frame: CGRect(x: 0, y: 80, width: 390, height: 58))
            extRoot.view.addSubview(extBar)
            defer { extBar.removeFromSuperview() }

            let stub = TabContainerStub()
            let (session, _) = try bootLaunch(
                "EXACT_SEARCH_TAB_FORMS_PLAN",
                label: "uitab-decline-ext-\(variant)",
                natives: stub,
                connected: variant == .warm
            )
            let nav = session.presenter.navigationHost
            var mirroredItem: UITabBarItem?
            var retainedTab: UITab?
            if variant == .warm {
                nav.retireTabs()
                stub.makeContainer = { stacks in
                    let item = stacks[0].tabBarItem!
                    mirroredItem = item
                    extBar.items = [item]
                    extBar.layoutIfNeeded()
                    return nil
                }
                nav.resync()
            } else {
                stub.onTabs = { controller, event in
                    guard event == 0, let firstPanel = nav.tabPanels.first,
                          let item = nav.tabStacks[firstPanel]?.tabBarItem else { return }
                    if variant == .coldRetainedUITab {
                        retainedTab = (controller as? UITabBarController)?.tabs.first
                    }
                    mirroredItem = item
                    extBar.items = [item]
                    extBar.layoutIfNeeded()
                }
                stub.makeContainer = { _ in nil }
                stub.connect()
                if variant == .coldRetainedUITab {
                    XCTAssertNotNil(retainedTab, "coldRetainedUITab variant must have retained an initial UITab")
                }
            }
            XCTAssertFalse(nav.hasAppTabContainer, "decline must keep Exact's tab container (\(variant))")
            XCTAssertNotNil(nav.tabController, "decline must retain Exact's UITabBarController (\(variant))")
            let item = try XCTUnwrap(mirroredItem)
            item.title = "LiveDecline"
            item.badgeValue = "74"
            extBar.setNeedsLayout()
            extBar.layoutIfNeeded()
            let labels = renderedLabels(in: extBar)
            XCTAssertTrue(labels.contains("LiveDecline") && labels.contains("74"),
                          "UITab decline (\(variant)) must preserve live updates on surviving external window bar (\(labels))")
            _ = retainedTab
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }
}

private final class PlaceholderCallbackTabBarController: UITabBarController {
    var onPlaceholderSetViewControllers: (() -> Void)?
    override func setViewControllers(_ viewControllers: [UIViewController]?, animated: Bool) {
        super.setViewControllers(viewControllers, animated: animated)
        if viewControllers?.count == 1 { onPlaceholderSetViewControllers?() }
    }
}

private final class CallbackTabBar: UITabBar {
    var onSetItemsNil: (() -> Void)?
    override func setItems(_ items: [UITabBarItem]?, animated: Bool) {
        super.setItems(items, animated: animated)
        if items == nil { onSetItemsNil?() }
    }
}

private final class RetireThenBuildBarOwner: UIViewController {
    let item: UITabBarItem
    let onRetire: () -> Void
    let onBarCreated: (UITabBar) -> Void

    init(item: UITabBarItem, onRetire: @escaping () -> Void, onBarCreated: @escaping (UITabBar) -> Void) {
        self.item = item
        self.onRetire = onRetire
        self.onBarCreated = onBarCreated
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        onRetire()
        let bar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
        onBarCreated(bar)
        view.addSubview(bar)
        bar.items = [item]
        bar.layoutIfNeeded()
    }
}

private final class LazyViewDidLoadBarOwner: UIViewController {
    let item: UITabBarItem
    let onBarCreated: (UITabBar) -> Void
    private var bar: UITabBar?

    init(item: UITabBarItem, onBarCreated: @escaping (UITabBar) -> Void) {
        self.item = item
        self.onBarCreated = onBarCreated
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        let bar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
        self.bar = bar
        onBarCreated(bar)
        view.addSubview(bar)
        bar.items = [item]
        bar.layoutIfNeeded()
    }

    override func didMove(toParent parent: UIViewController?) {
        super.didMove(toParent: parent)
        if parent != nil, let bar {
            self.bar = nil
            bar.removeFromSuperview()
        }
    }
}

private final class PreloadedBarRemovingOwner: UIViewController {
    var barToRemoveOnDidMove: UITabBar?

    override func didMove(toParent parent: UIViewController?) {
        super.didMove(toParent: parent)
        if parent != nil, let bar = barToRemoveOnDidMove {
            barToRemoveOnDidMove = nil
            bar.removeFromSuperview()
        }
    }
}

private final class EdgeWindowLeaveProbe: UIView {
    var onLeave: (() -> Void)?
    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil { onLeave?() }
    }
}
#endif
