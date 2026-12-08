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
            for _ in 0..<800 { owner.view.addSubview(UIView()) }
            var offeredItem: UITabBarItem?
            stub.makeContainer = { stacks in
                offeredItem = stacks[0].tabBarItem
                return owner
            }
            autoreleasepool { stub.connect() }
            let item = try XCTUnwrap(offeredItem)
            let start = CFAbsoluteTimeGetCurrent()
            for idx in 0..<300 {
                item.title = "T\(idx)"
            }
            let elapsed = CFAbsoluteTimeGetCurrent() - start
            XCTAssertLessThan(elapsed, 0.25, "retired item without standalone bar must bound per-turn scans (took \(elapsed)s)")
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
