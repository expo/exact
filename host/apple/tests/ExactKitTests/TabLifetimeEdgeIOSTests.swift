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
            weak var weakOffscreen = offscreenBar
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

        // 1. Direct makeTabs construction must reserve UISearchTab's identifier before ordinary panels.
        let built = nav.makeTabs(tabsModel.panels.map { _ in UIViewController() }, tabsModel)
        XCTAssertEqual(Set(built.map(\.identifier)).count, built.count,
                       "makeTabs must never emit duplicate UITab identifiers (\(built.map(\.identifier)))")
        XCTAssertTrue(built[searchIndex] is UISearchTab)
        XCTAssertEqual(built[searchIndex].identifier, searchID)
        XCTAssertNotEqual(built[ordinaryIndex].identifier, searchID)

        // 2. Cold decline rebuild (restoreBuiltTabs) must also keep all UITab identifiers unique and search lookup accurate.
        stub.makeContainer = { _ in nil }
        stub.connect()
        let tbc = try XCTUnwrap(nav.tabController)
        XCTAssertEqual(Set(tbc.tabs.map(\.identifier)).count, tbc.tabs.count,
                       "restoreBuiltTabs must keep all UITab identifiers unique (\(tbc.tabs.map(\.identifier)))")
        XCTAssertTrue(tbc.tab(forIdentifier: searchID) is UISearchTab,
                      "tab(forIdentifier:) for search ID must resolve to the UISearchTab")
        stub.makeContainer = nil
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
