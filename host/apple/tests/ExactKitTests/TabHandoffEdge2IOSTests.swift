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
        // 2. Retired item without a standalone bar stops scanning after 2 missed writes (bounded cost).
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
            XCTAssertLessThan(elapsed, 0.25, "retired item without standalone bar must stop scanning windows after 2 misses (took \(elapsed)s)")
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
