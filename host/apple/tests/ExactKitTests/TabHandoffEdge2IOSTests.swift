#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation
@testable import ExactNativeViews

/// Regression tests for unretained UITab identity preservation, accepted UITabBarController
/// non-rebuilding, deferred standalone bar sync after retiring controller dealloc, explicit
/// index-0 selection preservation during rebind, custom responder resign arbitration,
/// bounded deferred scan invalidation, DrawnTabContainer appearance balance, and reserved tab IDs.
final class TabHandoffEdge2IOSTests: XCTestCase {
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

    @available(iOS 18.0, *)
    func testUnretainedAndPartiallyRetainedUITabColdAcceptPreservesUnretainedControllerIdentity() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. No UITab retained -> every offered controller keeps its pre-offer identity.
        do {
            let stub = TabContainerStub()
            var session: ExactSession!
            var preStacks: [UIViewController] = []
            try autoreleasepool {
                (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "uitab-unretained", natives: stub)
                let nav = session.presenter.navigationHost
                XCTAssertTrue(nav.usesBuiltTabs)
                preStacks = nav.tabPanels.compactMap { nav.tabStacks[$0] }
            }
            var offeredSame: [Bool] = []
            stub.makeContainer = { stacks in
                offeredSame = zip(preStacks, stacks).map { $0 === $1 }
                let dest = UITabBarController()
                dest.setViewControllers(stacks, animated: false)
                return dest
            }
            autoreleasepool { stub.connect() }
            XCTAssertEqual(offeredSame, Array(repeating: true, count: preStacks.count),
                           "unretained UITabs must preserve every controller's identity across cold handoff")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. Only tab 0's UITab retained -> only tab 0 is replaced; tabs 1+ keep original identity.
        do {
            let stub = TabContainerStub()
            var session: ExactSession!
            var preStacks: [UIViewController] = []
            try autoreleasepool {
                (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "uitab-partial-retain", natives: stub)
                let nav = session.presenter.navigationHost
                preStacks = nav.tabPanels.compactMap { nav.tabStacks[$0] }
            }
            var retainedTab0: UITab?
            var offeredSame: [Bool] = []
            stub.onTabs = { controller, event in
                if event == 0, let tbc = controller as? UITabBarController {
                    retainedTab0 = tbc.tabs.first
                }
            }
            stub.makeContainer = { stacks in
                offeredSame = zip(preStacks, stacks).map { $0 === $1 }
                let dest = UITabBarController()
                var tabs: [UITab] = []
                for (idx, vc) in stacks.enumerated() {
                    tabs.append(UITab(title: "T\(idx)", image: nil, identifier: "partial-\(idx)") { _ in vc })
                }
                dest.setTabs(tabs, animated: false)
                return dest
            }
            autoreleasepool { stub.connect() }
            XCTAssertEqual(offeredSame, [false] + Array(repeating: true, count: preStacks.count - 1),
                           "retaining only tab 0's UITab must replace only tab 0")
            withExtendedLifetime(retainedTab0) {}
            stub.onTabs = nil
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    @available(iOS 18.0, *)
    func testAcceptedUITabBarControllerNotRebuiltAndAppStandaloneBarUntouched() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. UITab -> UITab handoff with UITabGroup + unrelated app standalone UITabBar.
        do {
            let stub = TabContainerStub()
            var session: ExactSession!
            try autoreleasepool {
                (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "accepted-uitab-no-rebuild", natives: stub)
            }
            let appBar = CountingTabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 50))
            let appItem = UITabBarItem(title: "AppOnly", image: nil, tag: 99)
            appBar.items = [appItem]
            appBar.selectedItem = appItem
            let dest = CountingUITabBarController()
            let delegate = RecordingTabDelegate()
            dest.delegate = delegate
            stub.makeContainer = { stacks in
                let group = UITabGroup(title: "Group", image: nil, identifier: "grp", children: []) { _ in stacks[0] }
                let t1 = UITab(title: "One", image: nil, identifier: "t1") { _ in stacks[1] }
                let t2 = UITab(title: "Two", image: nil, identifier: "t2") { _ in stacks[2] }
                dest.setTabs([group, t1, t2], animated: false)
                dest.selectedTab = t1
                dest.view.addSubview(appBar)
                dest.setTabsCalls = 0
                delegate.didSelectCalls = 0
                appBar.setItemsNilCalls = 0
                return dest
            }
            autoreleasepool { stub.connect() }
            XCTAssertEqual(dest.setTabsCalls, 0, "accepted iOS 18+ UITabBarController must not be rebuilt by setTabs([])")
            XCTAssertEqual(delegate.didSelectCalls, 0, "accepted iOS 18+ UITabBarController must not fire spurious didSelectTab")
            XCTAssertEqual(dest.selectedTab?.identifier, "t1")
            XCTAssertEqual(appBar.setItemsNilCalls, 0, "unrelated app-only standalone UITabBar must not receive setItems(nil)")
            XCTAssertTrue(appBar.selectedItem === appItem)
            dest.tabs[1].title = "LiveUITabToUITab"
            dest.tabs[1].badgeValue = "42"
            dest.tabBar.setNeedsLayout()
            dest.tabBar.layoutIfNeeded()
            let labels = renderedLabels(in: dest.tabBar)
            XCTAssertTrue(labels.contains("LiveUITabToUITab") && labels.contains("42"),
                          "accepted UITabBarController must live-update UITab title and badge (\(labels))")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. Legacy -> UITab handoff avoids setTabs rebuild / spurious didSelectTab and stays crash-free on edits.
        do {
            let stub = TabContainerStub()
            var session: ExactSession!
            try autoreleasepool {
                (session, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "legacy-to-uitab-no-rebuild", natives: stub)
            }
            let dest = CountingUITabBarController()
            let delegate = RecordingTabDelegate()
            dest.delegate = delegate
            stub.makeContainer = { stacks in
                var tabs: [UITab] = []
                for (idx, vc) in stacks.enumerated() {
                    tabs.append(UITab(title: "Tab\(idx)", image: nil, identifier: "leg-\(idx)") { _ in vc })
                }
                dest.setTabs(tabs, animated: false)
                dest.selectedTab = tabs[1]
                dest.setTabsCalls = 0
                delegate.didSelectCalls = 0
                return dest
            }
            autoreleasepool { stub.connect() }
            XCTAssertEqual(dest.setTabsCalls, 0, "retiring legacy TabController dealloc must not rebuild accepted UITabBarController")
            XCTAssertEqual(delegate.didSelectCalls, 0, "retiring legacy TabController dealloc must not fire spurious didSelectTab")
            XCTAssertEqual(dest.selectedTab?.identifier, "leg-1")
            dest.tabs[0].title = "LiveLegacyToUITab0"
            dest.tabs[0].badgeValue = "42"
            XCTAssertEqual(dest.tabBar.items?.first?.title, "LiveLegacyToUITab0")
            XCTAssertEqual(dest.tabBar.items?.first?.badgeValue, "42")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDeferredStandaloneBarAfterRetiringControllerDeallocLiveUpdatesAndStopsScanningWhenUnmounted() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. Deferred standalone bar mounted after retiring TabController deallocated live-updates.
        do {
            let stub = TabContainerStub()
            var session: ExactSession!
            var window: UIWindow!
            weak var weakRetiring: UIViewController?
            try autoreleasepool {
                (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "deferred-after-retire-dealloc", natives: stub)
                weakRetiring = session.presenter.navigationHost.tabController
            }
            let owner = UIViewController()
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in
                offeredItem = stacks[0].tabBarItem
                return owner
            }
            autoreleasepool { stub.connect() }
            waitFor("retiring TabController deallocated") { weakRetiring == nil }
            let bar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
            let item = try XCTUnwrap(offeredItem)
            bar.items = [item]
            bar.selectedItem = item
            owner.view.addSubview(bar)
            window.layoutIfNeeded()
            item.title = "DeferredLive"
            item.badgeValue = "88"
            bar.setNeedsLayout()
            bar.layoutIfNeeded()
            let labels = renderedLabels(in: bar)
            XCTAssertTrue(labels.contains("DeferredLive") && labels.contains("88"),
                          "deferred standalone bar mounted after retiring TabController deallocated must live-update (\(labels))")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. Retired item without a standalone bar bounds scans per turn, and still discovers a later mount.
        do {
            let stub = TabContainerStub()
            var session: ExactSession!
            try autoreleasepool {
                (session, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "deferred-scan-bounded", natives: stub)
            }
            let owner = UIViewController()
            let probes = (0..<200).map { _ in SubviewsCountingView() }
            for v in probes { owner.view.addSubview(v) }
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in
                offeredItem = stacks[0].tabBarItem
                return owner
            }
            autoreleasepool { stub.connect() }
            let item = try XCTUnwrap(offeredItem)
            for v in probes { v.subviewsReads = 0 }
            for idx in 0..<300 {
                item.title = "T\(idx)"
            }
            let viewReads = probes.reduce(0) { $0 + $1.subviewsReads }
            XCTAssertEqual(viewReads, 0, "retired item without standalone bar must not scan UIView.subviews (\(viewReads))")
            waitForMainQueue()
            let lateBar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
            lateBar.items = [item]
            lateBar.selectedItem = item
            owner.view.addSubview(lateBar)
            item.title = "LateTurnTitle"
            item.badgeValue = "33"
            lateBar.setNeedsLayout()
            lateBar.layoutIfNeeded()
            let lateLabels = renderedLabels(in: lateBar)
            XCTAssertTrue(lateLabels.contains("LateTurnTitle") && lateLabels.contains("33"),
                          "late-mounted standalone bar on a subsequent turn must still live-update (\(lateLabels))")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testRebindAdoptedTabBarControllersPreservesExplicitIndexZeroSelectionOverride() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        for mode in ["setIndex0", "setVC0", "plain"] {
            let stub = TabContainerStub()
            var session: ExactSession!
            try autoreleasepool {
                (session, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "rebind-sel-\(mode)", natives: stub)
            }
            let dest = SelectOverrideTabBarController()
            var offered: [UIViewController] = []
            stub.makeContainer = { stacks in
                offered = stacks
                dest.setViewControllers(stacks, animated: false)
                dest.selectedViewController = stacks[1]
                dest.activeMode = mode
                return dest
            }
            autoreleasepool { stub.connect() }
            dest.activeMode = "none"
            if mode == "plain" {
                XCTAssertTrue(dest.selectedViewController === offered[1],
                              "plain UITabBarController must preserve pre-rebind index-1 selection")
            } else {
                XCTAssertTrue(dest.selectedViewController === offered[0],
                              "rebindAdoptedTabBarControllers must preserve explicit index-0 selection (\(mode))")
            }
            offered[0].tabBarItem.title = "LiveAfterSel-\(mode)"
            dest.tabBar.setNeedsLayout()
            dest.tabBar.layoutIfNeeded()
            let labels = renderedLabels(in: dest.tabBar)
            XCTAssertTrue(labels.contains("LiveAfterSel-\(mode)"),
                          "rebound destination tabBar must live-update after \(mode) (\(labels))")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDeclinedLegacyCustomAndTextViewRespondersDistinguishExplicitAndInvoluntaryResign() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        for kind in ["custom", "textView"] {
            for explicit in [true, false] {
                let stub = TabContainerStub()
                let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "resp-\(kind)-\(explicit)", natives: stub)
                let tabs = try XCTUnwrap(session.presenter.navigationHost.tabController)
                let selected = try XCTUnwrap(tabs.selectedViewController)
                let responder: UIView = kind == "custom"
                    ? CustomFocusableView(frame: CGRect(x: 16, y: 120, width: 200, height: 40))
                    : UITextView(frame: CGRect(x: 16, y: 120, width: 200, height: 40))
                selected.view.addSubview(responder)
                window.layoutIfNeeded()
                XCTAssertTrue(responder.becomeFirstResponder())
                XCTAssertTrue(responder.isFirstResponder)
                stub.makeContainer = { stacks in
                    if explicit { XCTAssertTrue(responder.resignFirstResponder()) }
                    stacks[0].view.removeFromSuperview()
                    return nil
                }
                stub.connect()
                window.layoutIfNeeded()
                XCTAssertEqual(responder.isFirstResponder, !explicit,
                               "\(kind) explicit=\(explicit) must leave isFirstResponder=\(!explicit)")
                responder.removeFromSuperview()
                stub.makeContainer = nil
                session.destroy()
                sessions.removeAll { $0 === session }
            }
        }
    }

    func testUniqueTabIdentifierDoesNotStealReservedID() {
        var used = Set<String>()
        let reserved: Set<String> = ["inbox", "inbox#4"]
        let id0 = NavigationHost.uniqueTabIdentifier("inbox", panelID: 1, used: &used, reserved: reserved)
        let id1 = NavigationHost.uniqueTabIdentifier("inbox", panelID: 4, used: &used, reserved: reserved)
        let id2 = NavigationHost.uniqueTabIdentifier("inbox#4", panelID: 5, used: &used, reserved: reserved)
        XCTAssertEqual(id0, "inbox")
        XCTAssertEqual(id1, "inbox#4-2")
        XCTAssertEqual(id2, "inbox#4")
    }

    func testDrawnTabContainerSelectDuringAppearanceTransitionDeliversBalancedLifecycle() {
        let drawn = DrawnTabContainer()
        let c0 = LifecycleCountingController()
        let c1 = LifecycleCountingController()
        drawn.setViewControllers([c0, c1], selected: 0)
        drawn.loadViewIfNeeded()
        drawn.beginAppearanceTransition(true, animated: false)
        XCTAssertEqual(c0.willAppear, 1)
        XCTAssertEqual(c0.didAppear, 0)
        drawn.select(1)
        XCTAssertEqual(c0.willAppear, 1)
        XCTAssertEqual(c0.didAppear, 1)
        XCTAssertEqual(c0.willDisappear, 1)
        XCTAssertEqual(c0.didDisappear, 1)
        XCTAssertEqual(c1.willAppear, 1)
        XCTAssertEqual(c1.didAppear, 1)
        drawn.endAppearanceTransition()
        XCTAssertEqual(c0.willAppear, 1)
        XCTAssertEqual(c0.didAppear, 1)
        XCTAssertEqual(c0.willDisappear, 1)
        XCTAssertEqual(c0.didDisappear, 1)
        XCTAssertEqual(c1.willAppear, 1)
        XCTAssertEqual(c1.didAppear, 1)
        XCTAssertEqual(c1.willDisappear, 0)
        XCTAssertEqual(c1.didDisappear, 0)
    }

    func testDrawnTabContainerPendingAppearanceFinishesAfterReparentAndSkipsForeignDisappear() throws {
        // 1. Reparenting a pending appearing child away before teardown still delivers viewDidAppear.
        do {
            let drawn = DrawnTabContainer()
            let child = LifecycleCountingController()
            let successor = UIViewController()
            drawn.setViewControllers([child], selected: 0)
            drawn.loadViewIfNeeded()
            drawn.beginAppearanceTransition(true, animated: false)
            XCTAssertEqual(child.willAppear, 1)
            XCTAssertEqual(child.didAppear, 0)
            successor.addChild(child)
            successor.view.addSubview(child.view)
            child.didMove(toParent: successor)
            drawn.detachRemainingControllers()
            XCTAssertEqual(child.willAppear, 1, "reparented pending child must keep balanced willAppear")
            XCTAssertEqual(child.didAppear, 1, "finishPendingAppearance must end the appearance transition Exact began")
        }
        // 2. Replacing a child already reparented into a foreign parent sends no spurious disappear callbacks.
        do {
            let drawn = DrawnTabContainer()
            let stolen = LifecycleCountingController()
            let fresh = LifecycleCountingController()
            let other = LifecycleCountingController()
            let foreign = UIViewController()
            drawn.setViewControllers([stolen, other], selected: 0)
            drawn.loadViewIfNeeded()
            drawn.beginAppearanceTransition(true, animated: false)
            drawn.endAppearanceTransition()
            foreign.addChild(stolen)
            foreign.view.addSubview(stolen.view)
            stolen.didMove(toParent: foreign)
            let beforeWill = stolen.willDisappear
            let beforeDid = stolen.didDisappear
            drawn.setViewControllers([fresh, other], selected: 0)
            XCTAssertEqual(stolen.willDisappear, beforeWill, "foreign-owned child must not receive spurious willDisappear")
            XCTAssertEqual(stolen.didDisappear, beforeDid, "foreign-owned child must not receive spurious didDisappear")
            XCTAssertTrue(stolen.parent === foreign)
        }
    }

    func testReentrantRetirementWithLayoutDoesNotCrashOnOutgoingNavigationBar() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "retire-reentrant-layout", natives: stub)
        let nav = session.presenter.navigationHost
        stub.makeContainer = { _ in nil }
        stub.connect()
        let firstTBC = try XCTUnwrap(nav.tabController)
        let outgoingNav = try XCTUnwrap(nav.tabStack(0) as? UINavigationController)
        var installedSuccessor = false
        stub.onNavigation = { _, built in
            guard !built, !installedSuccessor else { return }
            installedSuccessor = true
            nav.sync(Batch(ops: [], timers: false, motion: false, clock: nil, error: nil))
            // Force layout and snapshot on the retiring bar and window while inside the retirement callback.
            outgoingNav.navigationBar.setNeedsLayout()
            outgoingNav.navigationBar.layoutIfNeeded()
            firstTBC.view.setNeedsLayout()
            firstTBC.view.layoutIfNeeded()
            window.setNeedsLayout()
            window.layoutIfNeeded()
            _ = window.snapshotView(afterScreenUpdates: true)
        }
        nav.retireTabs()
        window.layoutIfNeeded()
        XCTAssertTrue(installedSuccessor)
        XCTAssertTrue(nav.tabController !== firstTBC)
        XCTAssertTrue(outgoingNav.viewControllers.isEmpty, "outgoing stack must be emptied before retirement hatch runs")
        stub.onNavigation = nil
        stub.makeContainer = nil
    }

    func testAcceptedUITabContainerWithScratchStandaloneBarRebindsStackItemsCrashFree() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        for (planKey, connected, label) in [
            ("EXACT_SEARCH_TAB_FORMS_PLAN", false, "uitab-scratch-cold"),
            ("EXACT_FIXTURE_PLAN", true, "uitab-scratch-warm"),
        ] {
            let stub = TabContainerStub()
            let dest = UITabBarController()
            var offered: [UIViewController] = []
            let makeOwner: ([UIViewController]) -> UIViewController? = { stacks in
                offered = stacks
                let tabs = stacks.enumerated().map { idx, vc in
                    UITab(title: "Tab\(idx)", image: nil, identifier: "scratch-\(idx)") { _ in vc }
                }
                dest.setTabs(tabs, animated: false)
                if tabs.count > 1 { dest.selectedTab = tabs[1] }
                autoreleasepool {
                    let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
                    scratch.items = stacks.compactMap(\.tabBarItem)
                    scratch.layoutIfNeeded()
                }
                return dest
            }
            if connected { stub.makeContainer = makeOwner }
            let session: ExactSession = try autoreleasepool {
                let (s, _) = try bootLaunch(planKey, label: label, natives: stub, connected: connected)
                if !connected {
                    stub.makeContainer = makeOwner
                    stub.connect()
                }
                waitForMainQueue()
                return s
            }
            XCTAssertGreaterThanOrEqual(offered.count, 2, "\(label): expected at least 2 offered stacks")
            offered[1].tabBarItem.title = "SafeAfterScratch"
            offered[1].tabBarItem.badgeValue = "9"
            XCTAssertEqual(offered[1].tabBarItem.title, "SafeAfterScratch")
            XCTAssertEqual(offered[1].tabBarItem.badgeValue, "9")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDeferredStandaloneBarDiscoversMountAfterMultiplePreMountWrites() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        let bar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
        let owner = UIViewController()
        var captured: UITabBarItem?
        weak var retired: UITabBarController?
        let session: ExactSession = try autoreleasepool {
            let (s, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "premount-multi-writes", natives: stub)
            retired = s.presenter.navigationHost.tabController
            stub.makeContainer = { stacks in
                let first = stacks[0].tabBarItem!
                owner.addChild(stacks[0])
                stacks[0].didMove(toParent: owner)
                captured = first
                bar.items = [first]
                bar.layoutIfNeeded()
                return owner
            }
            stub.connect()
            waitForMainQueue()
            return s
        }
        waitFor("retired TabController deallocated") { retired == nil }
        let held = try XCTUnwrap(captured)
        // Two or more writes before mounting must not permanently disable deferred standalone discovery.
        held.title = "BeforeMount"
        held.badgeValue = "11"
        owner.view.addSubview(bar)
        held.title = "AfterMount"
        held.badgeValue = "22"
        bar.setNeedsLayout()
        bar.layoutIfNeeded()
        let labels = renderedLabels(in: bar)
        XCTAssertTrue(labels.contains("AfterMount"), "deferred bar must render updated title after 2+ pre-mount writes (\(labels))")
        XCTAssertTrue(labels.contains("22"), "deferred bar must render updated badge after 2+ pre-mount writes (\(labels))")
        stub.makeContainer = nil
        session.destroy()
        sessions.removeAll { $0 === session }
    }

    func testDeclinedRetainedForeignUITabPreservesForeignChildContainment() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        var retainedTab1: UITab?
        let foreignTBC = UITabBarController()
        let otherTab = UITab(title: "Other", image: nil, identifier: "f.other") { _ in UIViewController() }
        let (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "foreign-uitab-decline", natives: stub)
        let nav = session.presenter.navigationHost
        stub.onTabs = { controller, event in
            if event == 0, let tbc = controller as? UITabBarController, tbc.tabs.count > 1 {
                retainedTab1 = tbc.tabs[1]
            }
        }
        stub.makeContainer = { _ in
            if let tab1 = retainedTab1 {
                foreignTBC.setTabs([otherTab, tab1], animated: false)
                foreignTBC.loadViewIfNeeded()
                foreignTBC.view.layoutIfNeeded()
            }
            return nil
        }
        stub.connect()
        waitForMainQueue()
        let tab1 = try XCTUnwrap(retainedTab1)
        let tab1VC = try XCTUnwrap(tab1.viewController)
        XCTAssertTrue(foreignTBC.tabs.contains(where: { $0 === tab1 }), "foreign TBC keeps retained UITab")
        XCTAssertTrue(tab1VC.parent === foreignTBC, "declined restore must not detach retained UITab controller from foreign TBC")
        XCTAssertTrue(foreignTBC.children.contains(where: { $0 === tab1VC }), "foreign TBC must keep child containment intact")
        foreignTBC.selectedTab = tab1
        XCTAssertTrue(foreignTBC.selectedTab === tab1, "selecting retained UITab on foreign TBC must succeed without throwing")
        XCTAssertTrue(nav.tabStack(1) !== tab1VC, "Exact must have unpinned tab 1 onto a fresh stack")
        stub.onTabs = nil
        stub.makeContainer = nil
    }

    func testRebindAdoptedLegacyContainerPreservesExplicitMoreCustomizationAndItem() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. Subclass overriding customizableViewControllers and moreNavigationController.tabBarItem in setViewControllers keeps both.
        do {
            let stub = TabContainerStub()
            let overrideMore = UITabBarItem(tabBarSystemItem: .more, tag: 99)
            overrideMore.badgeValue = "M"
            let dest = MoreOverrideTabBarController()
            let (session, window) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "more-rebind-override", natives: stub)
            stub.makeContainer = { stacks in
                dest.setViewControllers(stacks, animated: false)
                dest.customizableViewControllers = [stacks[0]]
                let initialMore = UITabBarItem(tabBarSystemItem: .more, tag: 1)
                initialMore.badgeValue = "1"
                dest.moreNavigationController.tabBarItem = initialMore
                dest.overrideCustomizable = []
                dest.overrideMoreItem = overrideMore
                dest.overrideActive = true
                return dest
            }
            stub.connect()
            window.layoutIfNeeded()
            XCTAssertEqual(dest.customizableViewControllers?.count ?? -1, 0,
                           "explicit customizableViewControllers cleared in setViewControllers must not be overwritten")
            XCTAssertTrue(dest.moreNavigationController.tabBarItem === overrideMore,
                          "explicit moreNavigationController.tabBarItem set in setViewControllers must not be overwritten")
            XCTAssertEqual(dest.moreNavigationController.tabBarItem?.badgeValue, "M")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. Plain legacy 6-tab destination preserves pre-handoff customizableViewControllers and More tabBarItem.
        do {
            let stub = TabContainerStub()
            let initialMore = UITabBarItem(tabBarSystemItem: .more, tag: 42)
            initialMore.badgeValue = "42"
            let dest = UITabBarController()
            var expectedCustom: UIViewController?
            let (session, window) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "more-rebind-plain", natives: stub)
            stub.makeContainer = { stacks in
                dest.setViewControllers(stacks, animated: false)
                expectedCustom = stacks[0]
                dest.customizableViewControllers = [stacks[0]]
                dest.moreNavigationController.tabBarItem = initialMore
                return dest
            }
            stub.connect()
            window.layoutIfNeeded()
            XCTAssertEqual(dest.customizableViewControllers?.count, 1)
            XCTAssertTrue(dest.customizableViewControllers?.first === expectedCustom,
                          "plain legacy destination must preserve pre-handoff customizableViewControllers")
            XCTAssertTrue(dest.moreNavigationController.tabBarItem === initialMore,
                          "plain legacy destination must preserve pre-handoff moreNavigationController.tabBarItem")
            XCTAssertEqual(dest.moreNavigationController.tabBarItem?.badgeValue, "42")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDeferredStandaloneBarFreedBeforeFirstItemWriteStaysCrashFree() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        var session: ExactSession!
        var window: UIWindow!
        weak var weakRetiring: UIViewController?
        try autoreleasepool {
            (session, window) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "deferred-freed-before-write", natives: stub)
            weakRetiring = session.presenter.navigationHost.tabController
        }
        let owner = UIViewController()
        var offeredItem: UITabBarItem?
        stub.makeContainer = { stacks in
            offeredItem = stacks[0].tabBarItem
            return owner
        }
        autoreleasepool { stub.connect() }
        waitFor("retiring TabController deallocated") { weakRetiring == nil }
        let item = try XCTUnwrap(offeredItem)
        weak var weakStandaloneBar: UITabBar?
        autoreleasepool {
            let bar = UITabBar(frame: CGRect(x: 0, y: 0, width: 390, height: 58))
            weakStandaloneBar = bar
            bar.items = [item]
            bar.selectedItem = item
            owner.view.addSubview(bar)
            window.layoutIfNeeded()
            bar.setNeedsLayout()
            bar.layoutIfNeeded()
            bar.removeFromSuperview()
        }
        waitFor("standalone UITabBar deallocated before first item write") { weakStandaloneBar == nil }
        item.title = "AfterFreedStandaloneBar"
        item.badgeValue = "99"
        XCTAssertEqual(item.title, "AfterFreedStandaloneBar")
        XCTAssertEqual(item.badgeValue, "99")
        stub.makeContainer = nil
        session.destroy()
        sessions.removeAll { $0 === session }
    }

    func testDeferredStandaloneWatcherBoundsCrossTurnScansAndDisarmsForLazyUITabBarController() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. Plain custom container with no UITabBar reads zero `subviews` and stops deep layer scans after 2 turns.
        do {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "bounded-crossturn-plain", natives: stub)
            let owner = UIViewController()
            let wrapper = UIView(frame: CGRect(x: 0, y: 0, width: 200, height: 200))
            let nested = UIView(frame: wrapper.bounds)
            owner.view.addSubview(wrapper)
            wrapper.addSubview(nested)
            let probes = (0..<200).map { _ in SubviewsCountingView() }
            let layerProbes = (0..<200).map { _ in SublayersCountingView() }
            for v in probes { owner.view.addSubview(v) }
            for v in layerProbes { nested.addSubview(v) }
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in
                offeredItem = stacks[0].tabBarItem
                return owner
            }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded()
            waitForMainQueue()
            let item = try XCTUnwrap(offeredItem)
            for v in probes { v.subviewsReads = 0 }
            for v in layerProbes { v.countingLayer.sublayersReads = 0 }
            for turn in 1...2 {
                item.badgeValue = "\(turn)"
                waitForMainQueue()
            }
            let viewReadsTwoTurns = probes.reduce(0) { $0 + $1.subviewsReads }
            let layerReadsTwoTurns = layerProbes.reduce(0) { $0 + $1.countingLayer.sublayersReads }
            XCTAssertEqual(viewReadsTwoTurns, 0, "deferred watcher must not read UIView.subviews (\(viewReadsTwoTurns))")
            XCTAssertLessThanOrEqual(layerReadsTwoTurns, 400, "first two turns must full-scan at most once per turn (\(layerReadsTwoTurns))")
            for v in probes { v.subviewsReads = 0 }
            for v in layerProbes { v.countingLayer.sublayersReads = 0 }
            for turn in 3...5 {
                item.badgeValue = "\(turn)"
                waitForMainQueue()
            }
            let afterCapViews = probes.reduce(0) { $0 + $1.subviewsReads }
            let afterCapLayers = layerProbes.reduce(0) { $0 + $1.countingLayer.sublayersReads }
            XCTAssertEqual(afterCapViews, 0, "turns 3..5 must not read UIView.subviews")
            XCTAssertEqual(afterCapLayers, 0, "turns 3..5 must stop deep layer scans (\(afterCapLayers))")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. Lazy UITab-backed UITabBarController populated in viewDidLoad() performs zero deep scans on subsequent writes.
        do {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "lazy-tbc-zero-scans", natives: stub)
            var probes: [SubviewsCountingView] = []
            var layerProbes: [SublayersCountingView] = []
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in
                offeredItem = stacks[0].tabBarItem
                let lazy = LazyCountingTabsController(stacks: stacks) { vProbes, lProbes in
                    probes = vProbes
                    layerProbes = lProbes
                }
                return lazy
            }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded()
            waitForMainQueue()
            XCTAssertEqual(probes.count, 200, "lazy UITabBarController must have mounted its subviews")
            XCTAssertEqual(layerProbes.count, 200, "lazy UITabBarController must have mounted its deep sublayers")
            let item = try XCTUnwrap(offeredItem)
            for v in probes { v.subviewsReads = 0 }
            for v in layerProbes { v.countingLayer.sublayersReads = 0 }
            for turn in 1...5 {
                item.badgeValue = "L\(turn)"
                waitForMainQueue()
            }
            let totalViews = probes.reduce(0) { $0 + $1.subviewsReads }
            let totalLayers = layerProbes.reduce(0) { $0 + $1.countingLayer.sublayersReads }
            XCTAssertEqual(totalViews, 0, "lazy UITabBarController must perform zero UIView.subviews scans")
            XCTAssertEqual(totalLayers, 0, "lazy UITabBarController must perform zero deep CALayer.sublayers scans")
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDrawnTabContainerHandoffPressingAdoptedTabBeforeReturnSkipsForeignMount() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        let (session, window) = try bootLaunch("EXACT_MORE_TABS_PLAN", label: "drawn-adopt-select-reentry", natives: stub)
        let nav = session.presenter.navigationHost
        let root = try XCTUnwrap(nav.container)
        let tabs = try XCTUnwrap(NavigationTabs.of(root, session.presenter))
        session.presenter.apply(wireBatch([["op": "style", "id": Int(tabs.tablist.id),
                                            "style": ["appearance": "none", "written": ["appearance"]]]]))
        waitFor("DrawnTabContainer installed") { nav.tabOwner is DrawnTabContainer }
        let tab1ID = tabs.tabs[1].id
        let appContainer = UIViewController()
        var adoptedStacks: [UIViewController] = []
        stub.makeContainer = { stacks in
            adoptedStacks = stacks
            for s in stacks {
                appContainer.addChild(s)
                s.didMove(toParent: appContainer)
            }
            stacks[1].view.frame = appContainer.view.bounds
            appContainer.view.addSubview(stacks[1].view)
            session.presenter.press(tab1ID)
            return appContainer
        }
        autoreleasepool { stub.connect() }
        window.layoutIfNeeded()
        XCTAssertTrue(nav.tabOwner === appContainer, "app container must own the drawn tabs after handoff")
        XCTAssertEqual(nav.routerTab, 1, "pressed tab must remain selected")
        XCTAssertTrue(adoptedStacks[1].parent === appContainer, "adopted child must stay parented to app container")
        XCTAssertTrue(adoptedStacks[1].view.superview === appContainer.view, "adopted child view must stay in app container")
        stub.makeContainer = nil
        session.destroy()
        sessions.removeAll { $0 === session }
    }

    func testSplitTabRetainedUITabUnpinsIntoFreshSplitOnDeclineAndAccept() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        func bootSplitWithSearchTab(label: String, stub: TabContainerStub) throws -> (ExactSession, UIWindow, UInt32, UISplitViewController) {
            let (session, window) = try bootLaunch("EXACT_SPLIT_TABS_PLAN", label: label, natives: stub,
                                                   size: CGSize(width: 1100, height: 800))
            let nav = session.presenter.navigationHost
            let root = try XCTUnwrap(nav.container)
            let tabs = try XCTUnwrap(NavigationTabs.of(root, session.presenter))
            XCTAssertGreaterThanOrEqual(tabs.tabs.count, 2)
            session.presenter.apply(wireBatch([["op": "props", "id": Int(tabs.tabs[1].id), "set": ["rel": "search"]]]))
            waitFor("UITab mode active with SplitIOS tab 0") {
                nav.usesBuiltTabs && nav.tabController?.tabs.isEmpty == false && nav.tabStack(0) is UISplitViewController
            }
            let panel0 = try XCTUnwrap(nav.tabPanels.first)
            let splitVC = try XCTUnwrap(nav.tabSplits[panel0]?.controller)
            return (session, window, panel0, splitVC)
        }
        // 1. Decline: mounting retained SplitIOS UITab in a foreign UITabBarController keeps foreign containment intact.
        do {
            let stub = TabContainerStub()
            let (session, _, panel0, origSplitVC) = try bootSplitWithSearchTab(label: "split-uitab-decline", stub: stub)
            let nav = session.presenter.navigationHost
            var retainedTab0: UITab?
            let foreignTBC = UITabBarController()
            let otherTab = UITab(title: "Other", image: nil, identifier: "split.foreign.other") { _ in UIViewController() }
            stub.onTabs = { obj, event in
                if event == 0, let tbc = obj as? UITabBarController, !tbc.tabs.isEmpty {
                    retainedTab0 = tbc.tabs[0]
                }
            }
            stub.makeContainer = { _ in
                if let tab0 = retainedTab0 {
                    foreignTBC.setTabs([otherTab, tab0], animated: false)
                    foreignTBC.selectedTab = tab0
                    foreignTBC.loadViewIfNeeded()
                    foreignTBC.view.layoutIfNeeded()
                }
                return nil
            }
            autoreleasepool { stub.connect() }
            XCTAssertNotNil(retainedTab0)
            XCTAssertTrue(origSplitVC.parent === foreignTBC, "declined split tab must remain parented to foreign UITabBarController")
            XCTAssertTrue(foreignTBC.children.contains(where: { $0 === origSplitVC }), "foreign UITabBarController must keep original split child")
            let liveSplit = try XCTUnwrap(nav.tabSplits[panel0])
            XCTAssertTrue(liveSplit.controller !== origSplitVC, "Exact must unpin into a fresh SplitIOS rather than wrapping or stealing original")
            XCTAssertTrue(nav.tabStack(0) === liveSplit.controller)
            XCTAssertTrue(liveSplit.controller.parent === nav.tabController)
            XCTAssertFalse(liveSplit.held.isEmpty, "fresh SplitIOS must hold tab 0's live routes")
            stub.onTabs = nil
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. Accept: offered SplitIOS is independent of retainedTab0 so mounting retainedTab0 elsewhere cannot blank accepted tab.
        do {
            let stub = TabContainerStub()
            let (session, window, panel0, origSplitVC) = try bootSplitWithSearchTab(label: "split-uitab-accept", stub: stub)
            let nav = session.presenter.navigationHost
            var retainedTab0: UITab?
            var offeredSplit: UIViewController?
            let appTBC = UITabBarController()
            stub.onTabs = { obj, event in
                if event == 0, let tbc = obj as? UITabBarController, !tbc.tabs.isEmpty {
                    retainedTab0 = tbc.tabs[0]
                }
            }
            stub.makeContainer = { stacks in
                offeredSplit = stacks[0]
                let tabs = stacks.enumerated().map { idx, vc in
                    UITab(title: "App\(idx)", image: nil, identifier: "app.split.\(idx)") { _ in vc }
                }
                appTBC.setTabs(tabs, animated: false)
                appTBC.selectedTab = tabs[0]
                return appTBC
            }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded()
            let acceptedSplitVC = try XCTUnwrap(offeredSplit as? UISplitViewController)
            XCTAssertTrue(acceptedSplitVC !== origSplitVC, "accepted split tab must be a fresh SplitIOS controller")
            XCTAssertTrue(nav.tabSplits[panel0]?.controller === acceptedSplitVC)
            let tab0 = try XCTUnwrap(retainedTab0)
            let foreignTBC = UITabBarController()
            let foreignScene = try XCTUnwrap(hostedWindowScene())
            let foreignWin = UIWindow(windowScene: foreignScene)
            foreignWin.frame = CGRect(x: 0, y: 0, width: 402, height: 874)
            foreignWin.rootViewController = foreignTBC
            foreignWin.makeKeyAndVisible()
            foreignTBC.setTabs([tab0], animated: false)
            foreignTBC.selectedTab = tab0
            foreignWin.layoutIfNeeded()
            XCTAssertTrue(acceptedSplitVC.parent === appTBC, "mounting retained UITab in foreign TBC must not steal accepted SplitIOS")
            XCTAssertNotNil(acceptedSplitVC.view.window, "accepted SplitIOS must remain onscreen after retained UITab mounts elsewhere")
            foreignWin.isHidden = true
            foreignWin.rootViewController = nil
            foreignWin.windowScene = nil
            stub.onTabs = nil
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    func testDeclinedHandoffPreservesSiblingViewControllerFirstResponder() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        for key in ["EXACT_SEARCH_TAB_FORMS_PLAN", "EXACT_FIXTURE_PLAN"] {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch(key, label: "vc-responder-\(key)", natives: stub)
            let nav = session.presenter.navigationHost
            let selected = try XCTUnwrap(nav.tabController?.selectedViewController)
            let field = UITextField(frame: CGRect(x: 0, y: 0, width: 120, height: 36))
            selected.view.addSubview(field)
            XCTAssertTrue(field.becomeFirstResponder(), "\(key): initial text field must take focus")
            let rootVC = try XCTUnwrap(window.rootViewController)
            let siblingVC = FocusableViewController()
            rootVC.addChild(siblingVC)
            siblingVC.view.frame = CGRect(x: 0, y: 0, width: 40, height: 40)
            rootVC.view.addSubview(siblingVC.view)
            siblingVC.didMove(toParent: rootVC)
            var tookFocus = false
            stub.makeContainer = { _ in
                tookFocus = siblingVC.becomeFirstResponder()
                return nil
            }
            autoreleasepool { stub.connect() }
            XCTAssertTrue(tookFocus, "\(key): sibling UIViewController must become first responder during callback")
            XCTAssertTrue(siblingVC.isFirstResponder, "\(key): declined handoff must preserve UIViewController first responder")
            XCTAssertFalse(field.isFirstResponder, "\(key): declined handoff must not restore stale text field over sibling VC responder")
            siblingVC.willMove(toParent: nil)
            siblingVC.view.removeFromSuperview()
            siblingVC.removeFromParent()
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }

    private func finishSession(_ session: ExactSession, stub: TabContainerStub) {
        stub.onTabs = nil
        stub.onNavigation = nil
        stub.makeContainer = nil
        session.destroy()
        sessions.removeAll { $0 === session }
    }

    func testDeferredStandaloneWatcherProtectsAfterManyTurnsBurstAndExtraProperties() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. After 4 missed turns, mounting+freeing a standalone bar keeps all 10 properties crash-free,
        // and mounting a live standalone bar on turn 4 still discovers and live-updates title and badge.
        do {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "turn4-lifetime-and-live", natives: stub)
            let owner = UIViewController()
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in offeredItem = stacks[0].tabBarItem; return owner }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded(); waitForMainQueue()
            let item = try XCTUnwrap(offeredItem)
            for turn in 1...4 { item.badgeValue = "M\(turn)"; waitForMainQueue() }
            weak var weakScratch: UITabBar?
            autoreleasepool {
                let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 49))
                weakScratch = scratch
                owner.view.addSubview(scratch); scratch.items = [item]; scratch.layoutIfNeeded(); scratch.removeFromSuperview()
            }
            waitFor("turn-4 scratch bar deallocated") { weakScratch == nil }
            item.title = "AfterTurn4Freed"
            item.titlePositionAdjustment = UIOffset(horizontal: 1, vertical: -1)
            item.imageInsets = UIEdgeInsets(top: 1, left: 0, bottom: -1, right: 0)
            let app = UITabBarAppearance(); app.configureWithOpaqueBackground()
            item.standardAppearance = app; item.scrollEdgeAppearance = app
            XCTAssertEqual(item.title, "AfterTurn4Freed")
            let liveBar = UITabBar(frame: CGRect(x: 0, y: 600, width: 320, height: 49))
            owner.view.addSubview(liveBar); liveBar.items = [item]; liveBar.layoutIfNeeded()
            item.title = "Turn4LiveTitle"; item.badgeValue = "44"; liveBar.layoutIfNeeded()
            let labels = renderedLabels(in: liveBar)
            XCTAssertTrue(labels.contains("Turn4LiveTitle"), "turn-4 live standalone bar must update title (\(labels))")
            XCTAssertTrue(labels.contains("44"), "turn-4 live standalone bar must update badge (\(labels))")
            liveBar.removeFromSuperview()
            finishSession(session, stub: stub)
        }
        // 2. Burst of >maxSyncScansPerTurn writes in one turn keeps pre-write rebinding active.
        do {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "burst-same-turn-rebind", natives: stub)
            let owner = UIViewController()
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in offeredItem = stacks[0].tabBarItem; return owner }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded(); waitForMainQueue()
            let item = try XCTUnwrap(offeredItem)
            for i in 1...6 { item.badgeValue = "B\(i)" }
            weak var weakBurstBar: UITabBar?
            autoreleasepool {
                let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 49))
                weakBurstBar = scratch
                owner.view.addSubview(scratch); scratch.items = [item]; scratch.layoutIfNeeded(); scratch.removeFromSuperview()
            }
            waitFor("same-turn burst scratch bar deallocated") { weakBurstBar == nil }
            item.title = "AfterBurstSafe"
            XCTAssertEqual(item.title, "AfterBurstSafe")
            finishSession(session, stub: stub)
        }
    }

    func testLazyControllersReclaimScratchStandaloneBarBeforeDisarming() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. Legacy child UITabBarController mounted in viewDidLoad() after a freed scratch standalone bar.
        do {
            let stub = TabContainerStub()
            let (session, _) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "lazy-legacy-scratch-reclaim", natives: stub)
            var offeredItem: UITabBarItem?
            var childTBC: UITabBarController?
            stub.makeContainer = { stacks in
                offeredItem = stacks[0].tabBarItem
                return LazyScratchLegacyHost(stacks: stacks) { tbc in childTBC = tbc }
            }
            autoreleasepool { stub.connect() }
            let item = try XCTUnwrap(offeredItem), tbc = try XCTUnwrap(childTBC)
            // Write immediately post-connect (before any extra window.layoutIfNeeded()) to verify reclaim ran before disarm.
            item.title = "LazyLegacyLive"; tbc.tabBar.layoutIfNeeded()
            XCTAssertEqual(item.title, "LazyLegacyLive")
            XCTAssertTrue(renderedLabels(in: tbc.tabBar).contains("LazyLegacyLive"))
            finishSession(session, stub: stub)
        }
        // 2. Lazy UITab-backed UITabBarController touching items in a freed scratch standalone bar in viewDidLoad().
        do {
            let stub = TabContainerStub()
            let (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "lazy-uitab-scratch-reclaim", natives: stub)
            var offeredItems: [UITabBarItem] = []
            stub.makeContainer = { stacks in
                offeredItems = stacks.compactMap(\.tabBarItem)
                return LazyCountingTabsController(stacks: stacks, touchScratchBar: true) { _, _ in }
            }
            autoreleasepool { stub.connect() }
            XCTAssertGreaterThanOrEqual(offeredItems.count, 2)
            // Immediate writes on both selected (tab 0) and sibling (tab 1) items must stay crash-free.
            offeredItems[0].title = "AfterLazyUITabScratch0"
            offeredItems[1].title = "AfterLazyUITabScratch1"
            XCTAssertEqual(offeredItems[0].title, "AfterLazyUITabScratch0")
            XCTAssertEqual(offeredItems[1].title, "AfterLazyUITabScratch1")
            finishSession(session, stub: stub)
        }
        // 3. Deferred child UITabBarController mounted after connect + freed scratch standalone bar before first write.
        do {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "deferred-tbc-scratch-reclaim", natives: stub)
            let owner = UIViewController()
            var offeredStacks: [UIViewController] = []
            stub.makeContainer = { stacks in offeredStacks = stacks; return owner }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded(); waitForMainQueue()
            let tbc = UITabBarController()
            owner.addChild(tbc); tbc.view.frame = owner.view.bounds; owner.view.addSubview(tbc.view)
            tbc.viewControllers = offeredStacks; tbc.didMove(toParent: owner); window.layoutIfNeeded()
            let item = try XCTUnwrap(offeredStacks.first?.tabBarItem)
            weak var weakScratch: UITabBar?
            autoreleasepool {
                let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 49))
                weakScratch = scratch
                owner.view.addSubview(scratch); scratch.items = [item]; scratch.layoutIfNeeded(); scratch.removeFromSuperview()
            }
            waitFor("deferred TBC scratch bar deallocated") { weakScratch == nil }
            item.title = "DeferredTBCSafe"; tbc.tabBar.layoutIfNeeded()
            XCTAssertEqual(item.title, "DeferredTBCSafe")
            XCTAssertTrue(renderedLabels(in: tbc.tabBar).contains("DeferredTBCSafe"))
            finishSession(session, stub: stub)
        }
    }

    func testUITabHandoffScratchLegacyControllerStillLiveUpdatesStandaloneBar() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        let (session, window) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "uitab-scratch-legacy-tbc", natives: stub)
        let owner = UIViewController()
        let bar = UITabBar(frame: CGRect(x: 0, y: 600, width: 320, height: 49))
        var offeredItem: UITabBarItem?
        stub.makeContainer = { stacks in
            offeredItem = stacks[0].tabBarItem
            autoreleasepool {
                let scratchTBC = UITabBarController()
                scratchTBC.viewControllers = stacks
                scratchTBC.loadViewIfNeeded(); scratchTBC.view.layoutIfNeeded()
                scratchTBC.viewControllers = []
            }
            owner.view.addSubview(bar); bar.items = stacks.compactMap(\.tabBarItem); bar.layoutIfNeeded()
            return owner
        }
        autoreleasepool { stub.connect() }
        window.layoutIfNeeded(); waitForMainQueue()
        let item = try XCTUnwrap(offeredItem)
        item.title = "AfterScratchLegacy"; item.badgeValue = "7"; bar.layoutIfNeeded()
        let labels = renderedLabels(in: bar)
        XCTAssertTrue(labels.contains("AfterScratchLegacy"), "standalone bar must update title after scratch legacy TBC (\(labels))")
        XCTAssertTrue(labels.contains("7"), "standalone bar must update badge after scratch legacy TBC (\(labels))")
        bar.removeFromSuperview()
        finishSession(session, stub: stub)
    }

    func testDrawnTabContainerMountSelectedRechecksSelectionAndReparentingInViewDidLoad() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let scene = try XCTUnwrap(hostedWindowScene())
        let win = UIWindow(windowScene: scene)
        win.frame = CGRect(x: 0, y: 0, width: 320, height: 480)
        // 1. Child whose viewDidLoad() selects sibling tab must not mount the deselected child's view.
        do {
            let drawn = DrawnTabContainer()
            let tab1 = LifecycleCountingController()
            let tab0 = ViewDidLoadMutatingController { [weak drawn] _ in
                drawn?.select(1)
            }
            win.rootViewController = drawn
            win.makeKeyAndVisible()
            drawn.setViewControllers([tab0, tab1], selected: 0)
            win.layoutIfNeeded()
            XCTAssertTrue(drawn.selectedViewController === tab1, "selection changed in viewDidLoad must stick")
            XCTAssertNil(tab0.viewIfLoaded?.superview, "deselected child view must not be mounted over new selection")
            XCTAssertTrue(tab1.view.superview === drawn.view, "newly selected tab1 view must be mounted")
            XCTAssertEqual(tab1.willAppear, tab1.didAppear, "tab1 appearance transitions must stay balanced")
        }
        // 2. Child whose viewDidLoad() reparents itself into a foreign VC must not be stolen back.
        do {
            let drawn = DrawnTabContainer()
            let foreign = UIViewController()
            foreign.loadViewIfNeeded()
            let tab0 = ViewDidLoadMutatingController { child in
                foreign.addChild(child)
                foreign.view.addSubview(child.view)
                child.didMove(toParent: foreign)
            }
            win.rootViewController = drawn
            win.makeKeyAndVisible()
            drawn.setViewControllers([tab0], selected: 0)
            win.layoutIfNeeded()
            XCTAssertTrue(tab0.parent === foreign, "reparented child must stay parented to foreign controller")
            XCTAssertTrue(tab0.view.superview === foreign.view, "reparented child view must remain in foreign view")
        }
        win.isHidden = true
        win.rootViewController = nil
        win.windowScene = nil
    }

    func testRetireTabsDetachesSplitInspectorAndDeliversFalseHatch() throws {
        guard #available(iOS 26.0, *) else { throw XCTSkip("split inspector column requires iOS 26") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        let stub = TabContainerStub()
        var navEvents: [(ObjectIdentifier, Bool)] = []
        stub.onNavigation = { obj, built in
            navEvents.append((ObjectIdentifier(obj), built))
        }
        let (session, window) = try bootLaunch("EXACT_SPLIT_TABS_PLAN", label: "retire-split-inspector",
                                               natives: stub, connected: true,
                                               size: CGSize(width: 1100, height: 800))
        let nav = session.presenter.navigationHost
        let split = try XCTUnwrap(nav.split)
        split.controller.traitOverrides.horizontalSizeClass = .regular
        window.layoutIfNeeded()
        waitFor("split expanded") { !split.controller.isCollapsed }
        let northID = try XCTUnwrap(session.presenter.views.values.first(where: { $0.props["testId"] == "library-North" })?.id)
        session.presenter.press(northID)
        waitFor("detail route pushed") { split.shown.count == 2 }
        let openNotesID = try XCTUnwrap(session.presenter.views.values.first(where: { $0.props["testId"] == "open-notes" })?.id)
        session.presenter.press(openNotesID)
        waitFor("notes route pushed") { split.shown.count == 3 }
        let notesRoute = try XCTUnwrap(split.shown.last?.node)
        session.presenter.apply(wireBatch([["op": "props", "id": Int(notesRoute.id),
                                            "set": ["navigationPresentation": "modal", "navigationInspector": "true"]]]))
        waitFor("split inspector mounted") { split.inspector != nil && split.inspecting != nil }
        let inspectorNav = try XCTUnwrap(split.inspector)
        XCTAssertNotNil(nav.stacks[ObjectIdentifier(inspectorNav)], "inspector stack must be registered before retireTabs")
        nav.retireTabs()
        waitFor("tabs retired") { nav.tabOwner == nil }
        XCTAssertNil(nav.stacks[ObjectIdentifier(inspectorNav)], "retireTabs must unregister split inspector stack")
        XCTAssertTrue(inspectorNav.viewControllers.isEmpty, "retireTabs must empty split inspector stack")
        XCTAssertTrue(navEvents.contains(where: { $0.0 == ObjectIdentifier(inspectorNav) && $0.1 == false }),
                      "retireTabs must deliver built=false navigation hatch for split inspector")
        stub.onNavigation = nil
        session.destroy()
        sessions.removeAll { $0 === session }
    }

    func testLegacyDeclineRestoresFirstResponderAfterContainmentStealingAndPreservesAccessibilityStyle() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITab requires iOS 18") }
        guard hostedWindowScene() != nil else { throw missing("scene", "requires hosted window scene") }
        // 1. Legacy decline after containment stealing restores BOTH UITextField and UIViewController responders,
        // while explicit UIViewController resign stays resigned.
        for mode in ["textField-steal", "vc-steal", "vc-explicit-resign"] {
            let stub = TabContainerStub()
            let (session, window) = try bootLaunch("EXACT_FIXTURE_PLAN", label: "decline-\(mode)", natives: stub)
            let tabs = try XCTUnwrap(session.presenter.navigationHost.tabController)
            let selected = try XCTUnwrap(tabs.selectedViewController)
            let responder: UIResponder
            var cleanup: () -> Void = {}
            if mode == "textField-steal" {
                let field = UITextField(frame: CGRect(x: 16, y: 120, width: 200, height: 40))
                selected.view.addSubview(field)
                responder = field
                cleanup = { field.removeFromSuperview() }
            } else {
                let childVC = FocusableViewController()
                selected.addChild(childVC)
                childVC.view.frame = CGRect(x: 16, y: 120, width: 200, height: 40)
                selected.view.addSubview(childVC.view)
                childVC.didMove(toParent: selected)
                responder = childVC
                cleanup = {
                    childVC.willMove(toParent: nil)
                    childVC.view.removeFromSuperview()
                    childVC.removeFromParent()
                }
            }
            window.layoutIfNeeded()
            XCTAssertTrue(responder.becomeFirstResponder(), "\(mode): must become first responder")
            let thief = UIViewController()
            thief.loadViewIfNeeded()
            stub.makeContainer = { stacks in
                if mode == "vc-explicit-resign" {
                    XCTAssertTrue(responder.resignFirstResponder())
                    stacks[0].view.removeFromSuperview()
                } else {
                    thief.addChild(stacks[0])
                    thief.view.addSubview(stacks[0].view)
                    stacks[0].didMove(toParent: thief)
                }
                return nil
            }
            autoreleasepool { stub.connect() }
            window.layoutIfNeeded()
            let shouldRestore = mode != "vc-explicit-resign"
            XCTAssertEqual(responder.isFirstResponder, shouldRestore,
                           "\(mode): expected isFirstResponder=\(shouldRestore)")
            cleanup()
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
        // 2. UITab decline preserves accessibilityNavigationStyle and accessibilityContainerType.
        do {
            let stub = TabContainerStub()
            let (session, _) = try bootLaunch("EXACT_SEARCH_TAB_FORMS_PLAN", label: "decline-a11y-style", natives: stub)
            let nav = session.presenter.navigationHost
            stub.onTabs = { obj, event in
                guard event == 0, let tbc = obj as? UITabBarController, let tab0 = tbc.tabs.first else { return }
                tab0.accessibilityNavigationStyle = .combined
                tab0.accessibilityContainerType = .semanticGroup
            }
            stub.makeContainer = { _ in nil }
            autoreleasepool { stub.connect() }
            let restored = try XCTUnwrap(nav.tabController?.tabs.first)
            XCTAssertEqual(restored.accessibilityNavigationStyle, .combined)
            XCTAssertEqual(restored.accessibilityContainerType, .semanticGroup)
            stub.onTabs = nil
            stub.makeContainer = nil
            session.destroy()
            sessions.removeAll { $0 === session }
        }
    }
}

private final class SublayersCountingLayer: CALayer {
    var sublayersReads = 0
    override var sublayers: [CALayer]? {
        get {
            sublayersReads += 1
            return super.sublayers
        }
        set { super.sublayers = newValue }
    }
}

private final class SublayersCountingView: UIView {
    override class var layerClass: AnyClass { SublayersCountingLayer.self }
    var countingLayer: SublayersCountingLayer { layer as! SublayersCountingLayer }
}

private final class ViewDidLoadMutatingController: UIViewController {
    private let onLoad: (UIViewController) -> Void
    init(_ onLoad: @escaping (UIViewController) -> Void) {
        self.onLoad = onLoad
        super.init(nibName: nil, bundle: nil)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
    override func viewDidLoad() {
        super.viewDidLoad()
        onLoad(self)
    }
}

private final class LazyScratchLegacyHost: UIViewController {
    private let stacks: [UIViewController]
    private let onBuilt: (UITabBarController) -> Void
    init(stacks: [UIViewController], onBuilt: @escaping (UITabBarController) -> Void) {
        self.stacks = stacks
        self.onBuilt = onBuilt
        super.init(nibName: nil, bundle: nil)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
    override func viewDidLoad() {
        super.viewDidLoad()
        autoreleasepool {
            let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 49))
            view.addSubview(scratch)
            scratch.items = stacks.compactMap(\.tabBarItem)
            scratch.layoutIfNeeded()
            scratch.removeFromSuperview()
        }
        let tbc = UITabBarController()
        addChild(tbc)
        tbc.view.frame = view.bounds
        view.addSubview(tbc.view)
        tbc.viewControllers = stacks
        tbc.didMove(toParent: self)
        onBuilt(tbc)
    }
}

private final class SubviewsCountingView: UIView {
    var subviewsReads = 0
    override var subviews: [UIView] {
        subviewsReads += 1
        return super.subviews
    }
}

@available(iOS 18.0, *)
private final class LazyCountingTabsController: UITabBarController {
    private let stacks: [UIViewController]
    private let touchScratchBar: Bool
    private let onBuilt: ([SubviewsCountingView], [SublayersCountingView]) -> Void
    init(stacks: [UIViewController], touchScratchBar: Bool = false,
         onBuilt: @escaping ([SubviewsCountingView], [SublayersCountingView]) -> Void) {
        self.stacks = stacks
        self.touchScratchBar = touchScratchBar
        self.onBuilt = onBuilt
        super.init(nibName: nil, bundle: nil)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
    override func viewDidLoad() {
        super.viewDidLoad()
        let wrapper = UIView(frame: CGRect(x: 0, y: 0, width: 200, height: 200))
        let nested = UIView(frame: wrapper.bounds)
        view.addSubview(wrapper)
        wrapper.addSubview(nested)
        let probes = (0..<200).map { _ in SubviewsCountingView() }
        let layerProbes = (0..<200).map { _ in SublayersCountingView() }
        for v in probes { view.addSubview(v) }
        for v in layerProbes { nested.addSubview(v) }
        onBuilt(probes, layerProbes)
        let built = stacks.enumerated().map { idx, vc in
            UITab(title: "Lazy\(idx)", image: nil, identifier: "lazy.tab.\(idx)") { _ in vc }
        }
        setTabs(built, animated: false)
        if touchScratchBar {
            autoreleasepool {
                let scratch = UITabBar(frame: CGRect(x: 0, y: 0, width: 320, height: 49))
                view.addSubview(scratch)
                scratch.items = stacks.compactMap(\.tabBarItem)
                scratch.layoutIfNeeded()
                scratch.removeFromSuperview()
            }
        }
    }
}

private final class FocusableViewController: UIViewController {
    override var canBecomeFirstResponder: Bool { true }
}

private final class MoreOverrideTabBarController: UITabBarController {
    var overrideActive = false
    var overrideCustomizable: [UIViewController]?
    var overrideMoreItem: UITabBarItem?
    override func setViewControllers(_ viewControllers: [UIViewController]?, animated: Bool) {
        super.setViewControllers(viewControllers, animated: animated)
        guard overrideActive, (viewControllers?.count ?? 0) > 5 else { return }
        if let custom = overrideCustomizable { customizableViewControllers = custom }
        if let moreItem = overrideMoreItem { moreNavigationController.tabBarItem = moreItem }
    }
}

private final class SelectOverrideTabBarController: UITabBarController {
    var activeMode = "none"
    override func setViewControllers(_ viewControllers: [UIViewController]?, animated: Bool) {
        super.setViewControllers(viewControllers, animated: animated)
        guard let vcs = viewControllers, vcs.count >= 2 else { return }
        switch activeMode {
        case "setIndex0": selectedIndex = 0
        case "setVC0": selectedViewController = vcs[0]
        case "setVC1": selectedViewController = vcs[1]
        default: break
        }
    }
}

private final class CustomFocusableView: UIView {
    override var canBecomeFirstResponder: Bool { true }
}

private final class CountingTabBar: UITabBar {
    var setItemsNilCalls = 0
    override func setItems(_ items: [UITabBarItem]?, animated: Bool) {
        if items == nil { setItemsNilCalls += 1 }
        super.setItems(items, animated: animated)
    }
}

@available(iOS 18.0, *)
private final class CountingUITabBarController: UITabBarController {
    var setTabsCalls = 0
    override func setTabs(_ tabs: [UITab], animated: Bool) {
        setTabsCalls += 1
        super.setTabs(tabs, animated: animated)
    }
}

@available(iOS 18.0, *)
private final class RecordingTabDelegate: NSObject, UITabBarControllerDelegate {
    var didSelectCalls = 0
    func tabBarController(_ tabBarController: UITabBarController, didSelectTab selectedTab: UITab, previousTab: UITab?) {
        didSelectCalls += 1
    }
}

private final class LifecycleCountingController: UIViewController {
    var willAppear = 0
    var didAppear = 0
    var willDisappear = 0
    var didDisappear = 0

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        willAppear += 1
    }
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        didAppear += 1
    }
    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        willDisappear += 1
    }
    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        didDisappear += 1
    }
}
#endif
