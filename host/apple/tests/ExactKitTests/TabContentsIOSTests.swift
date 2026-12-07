#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation
@testable import ExactNativeViews

/// LLP 1075.003 §3.6: a tab container the app owns sends Exact its intents
/// (`ExactTabContents.back`, `open`), which Exact applies as the platform and
/// the router do. Over the native fixture's segmented container
/// (`EXACT_FIXTURE_CONTAINER=app`), whose `goBack` and `open(_:)` send them.
final class TabContentsIOSTests: XCTestCase {
    private var window: UIWindow?
    private var sessions: [ExactSession] = []
    private var animationsWereEnabled = true

    override func setUp() {
        super.setUp()
        animationsWereEnabled = UIView.areAnimationsEnabled
        UIView.setAnimationsEnabled(false)
        setenv("EXACT_FIXTURE_CONTAINER", "app", 1)
    }

    override func tearDown() {
        for session in sessions { session.destroy() }
        sessions = []
        window?.isHidden = true
        window = nil
        unsetenv("EXACT_FIXTURE_CONTAINER")
        NativeViews.uninstallTable()
        UIView.setAnimationsEnabled(animationsWereEnabled)
        super.tearDown()
    }

    /// The container's Back goes back from the selected route as the
    /// platform's Back does, and the stack follows the router; at the stack's
    /// root there is nothing to go back to, and Exact says so when the
    /// queued Back runs.
    func testTheAppsContainerGoesBackAsThePlatformsBackDoes() throws {
        let session = try fixture("contents-back")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        let home = try XCTUnwrap(navigation.tabStack(0) as? UINavigationController)
        try pushDetail(session, home)
        goBack(owner)
        waitFor("the stack followed the router back") {
            home.viewControllers.count == 1 && !navigation.inTransition && !session.presenter.views.values.contains { $0.props["testId"] == "route-detail" }
        }
        XCTAssertEqual(journal(session, "tabs: back() refused"), 0)
        goBack(owner)
        waitFor("refused as it runs: nothing to go back to at the root") { self.journal(session, "tabs: back() refused") == 1 }
        XCTAssertEqual(home.viewControllers.count, 1)
    }

    /// The container's Back is the Back of the stack in front: under a sheet
    /// whose own stack shows its root, nothing is beneath it, so the Back is
    /// refused and the sheet stays.
    func testTheAppsContainersBackIsRefusedUnderASheet() throws {
        guard hostedWindowScene() != nil else { throw missing("scene", "a presentation completes only in a scene's window") }
        let session = try fixture("contents-back-sheet")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        try tapNode(session, "detail")
        waitFor("Detail is pushed") { navigation.navigation?.viewControllers.count == 2 && !navigation.inTransition }
        // Pressed as its handler is: the button is Home's, under Detail
        session.presenter.press(try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "open-note" }).id)
        waitFor("Note is presented") {
            !navigation.presentedNavigations.isEmpty && !navigation.inTransition && !session.presenter.modalHost.inTransition
        }
        let home = try XCTUnwrap(navigation.tabStack(0) as? UINavigationController)
        goBack(owner)
        waitFor("refused as it runs: nothing beneath the sheet's root") {
            self.journal(session, nothingBeneath) == 1
        }
        XCTAssertFalse(navigation.presentedNavigations.isEmpty, "the sheet stays")
        XCTAssertEqual(home.viewControllers.count, 2, "and Detail under it")
    }

    /// The container opens a URL as one that arrived from the system: the
    /// router goes there, and the container shows the tab it chose; empty
    /// text is not taken, and the container's refusal is journaled.
    func testTheAppsContainerOpensAURLAsOneThatArrived() throws {
        let session = try fixture("contents-open")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        let second = try XCTUnwrap(navigation.tabStack(1))
        let control = try segmentedControl(owner)
        owner.perform(Selector(("open:")), with: "/second")
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, true, "queued")
        waitFor("the router chose the second tab, which the container shows") {
            navigation.primaryNavigation === second && !navigation.inTransition && control.selectedSegmentIndex == 1
        }
        XCTAssertEqual(journal(session, "tabs: open(/second) refused"), 0)
        owner.perform(Selector(("open:")), with: "")
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, false, "empty text")
        XCTAssertEqual(journal(session, "tabs: open() refused"), 1)
    }

    /// A URL over 64 KB is refused at the asking and not queued. The
    /// refusals name it without its query and fragment, where tokens usually
    /// travel; a path of 64 KB as it is, and a longer one by the whole URL's
    /// length.
    func testTheAppsContainerRefusesAURLOver64KBAndJournalsItWithoutItsQuery() throws {
        let session = try fixture("contents-open-long")
        let owner = try XCTUnwrap(session.presenter.navigationHost.tabOwner)
        let url = "/second?token=" + String(repeating: "a", count: hatchTextBytes) + "#part"
        owner.perform(Selector(("open:")), with: url)
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, false, "over 64 KB")
        XCTAssertEqual(session.presenter.elements.inFlight, 0, "not queued")
        XCTAssertEqual(journal(session, "hatch tabs: open(/second) refused: \(url.utf8.count) bytes is over 64 KB"), 1, "Exact says why")
        XCTAssertEqual(journal(session, "open(/second) refused"), 2, "and the container's call is refused, by the same name")
        XCTAssertEqual(journal(session, "token="), 0)
        XCTAssertEqual(journal(session, "#part"), 0)
        let path = "/" + String(repeating: "b", count: hatchTextBytes) + "?key=k"
        owner.perform(Selector(("open:")), with: path)
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, false, "over 64 KB")
        XCTAssertEqual(journal(session, "hatch tabs: open(\(path.utf8.count) bytes) refused: \(path.utf8.count) bytes is over 64 KB"), 1, "Exact names it by its length")
        XCTAssertEqual(journal(session, "open(\(path.utf8.count) bytes) refused"), 2, "and so does the container")
        XCTAssertEqual(journal(session, "bbbbbbbbbbbbbbbb"), 0)
        XCTAssertEqual(journal(session, "key="), 0)
        // A path of exactly 64 KB is named as it is on both sides, which holds the module's copy of the bound to the host's
        let edge = "/" + String(repeating: "d", count: hatchTextBytes - 1)
        owner.perform(Selector(("open:")), with: edge + "?key=k")
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, false, "over 64 KB")
        XCTAssertEqual(journal(session, "tabs: open(\(edge)) refused"), 2, "both refusals name the path")
    }

    /// A URL of 64 KB is taken. With the act queue full, a URL is refused,
    /// and the queue names it without its query and fragment, and by its `?`
    /// or `#` when it begins with one.
    func testTheAppsContainerTakesA64KBURLAndAFullQueueRefusesOneWithoutItsQuery() throws {
        let session = try fixture("contents-open-full")
        let owner = try XCTUnwrap(session.presenter.navigationHost.tabOwner)
        let elements = session.presenter.elements
        let bound = "/second?" + String(repeating: "c", count: hatchTextBytes - 8)
        XCTAssertEqual(bound.utf8.count, hatchTextBytes)
        owner.perform(Selector(("open:")), with: bound)
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, true, "64 KB is within the bound")
        for _ in elements.inFlight..<ElementHatches.maxQueued { owner.perform(Selector(("open:")), with: "/second") }
        XCTAssertEqual(elements.inFlight, ElementHatches.maxQueued)
        owner.perform(Selector(("open:")), with: "/second?token=t#part")
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, false, "the queue is full")
        XCTAssertEqual(journal(session, "hatch tabs: open(/second) refused: the act queue is full"), 1)
        owner.perform(Selector(("open:")), with: "?token=t#part")
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, false, "the queue is full")
        XCTAssertEqual(journal(session, "hatch tabs: open(?) refused: the act queue is full"), 1, "named by its `?`, not as an empty URL")
        XCTAssertEqual(journal(session, "tabs: open(?) refused"), 2, "and so is the container's call")
        owner.perform(Selector(("open:")), with: "#part")
        XCTAssertEqual(journal(session, "tabs: open(#) refused"), 2, "one that begins with its fragment by its `#`")
        XCTAssertEqual(journal(session, "token="), 0)
        XCTAssertEqual(journal(session, "#part"), 0)
    }

    /// An intent sent from inside the container's `onSelect`, which Exact
    /// calls while it applies the router's choice, moves nothing inside the
    /// callback, and the router and the container end at the tab it opens.
    func testAnIntentSentFromInsideOnSelectLeavesTheRouterAndTheContainerAgreeing() throws {
        let session = try fixture("contents-reentry")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        let home = try XCTUnwrap(navigation.tabStack(0))
        let control = try segmentedControl(owner)
        owner.setValue("/", forKey: "openOnNextSelect")
        owner.perform(Selector(("open:")), with: "/second")
        waitFor("the router and the container at Home again") {
            navigation.routerTab == 0 && navigation.primaryNavigation === home && control.selectedSegmentIndex == 0
                && !navigation.inTransition && owner.value(forKey: "openOnNextSelect") == nil
        }
        XCTAssertEqual(owner.value(forKey: "selectedJustAfterOpen") as? Int, 1, "nothing moved inside onSelect")
        XCTAssertEqual(journal(session, "refused"), 0)
    }

    /// A Back the container sends from inside its `onSelect`, which Exact
    /// calls while it applies the router's choice of another tab, is the Back
    /// of the tab chosen: it runs once that choice is applied, so the tab
    /// left keeps its stack, and the chosen tab's root has nothing beneath.
    func testABackSentFromInsideOnSelectIsTheChosenTabsBack() throws {
        let session = try fixture("contents-back-reentry")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        let home = try XCTUnwrap(navigation.tabStack(0) as? UINavigationController)
        let second = try XCTUnwrap(navigation.tabStack(1))
        let control = try segmentedControl(owner)
        try pushDetail(session, home)
        owner.setValue(true, forKey: "backOnNextSelect")
        // The control's action, as a tap sends it: a bare test run has no application to send it through
        control.selectedSegmentIndex = 1
        owner.perform(Selector(("chose")))
        waitFor("refused as it runs: the second tab's root has nothing beneath") {
            self.journal(session, nothingBeneath) == 1
        }
        XCTAssertTrue(navigation.primaryNavigation === second, "the second tab in front")
        XCTAssertEqual(home.viewControllers.count, 2, "Home keeps Detail")
    }

    /// Intents queued before their container's term ended do not run in a
    /// later term, though a successor holds the tabs when they come to run:
    /// the containers after the sender did not send them.
    func testAnIntentQueuedBeforeItsContainerRetiredIsRefused() throws {
        let session = try fixture("contents-retired")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        let home = try XCTUnwrap(navigation.tabStack(0) as? UINavigationController)
        try pushDetail(session, home)
        goBack(owner)
        let control = try segmentedControl(owner)
        control.selectedSegmentIndex = 1
        owner.perform(Selector(("chose")))
        owner.perform(Selector(("open:")), with: "/second")
        let refused = "hatch tabs: an intent refused: the container that sent it retired"
        XCTAssertEqual(journal(session, refused), 0, "nothing ran within the turn")
        XCTAssertEqual(navigation.routerTab, 0, "the router is at Home still")
        XCTAssertEqual(home.viewControllers.count, 2, "with Detail")
        // The tabs' containers built again, as a change to the tabs builds them (`reshape`)
        navigation.retireTabs()
        navigation.sync(Batch(ops: [], timers: false, motion: false, clock: nil, error: nil))
        let successor = try XCTUnwrap(navigation.tabOwner, "a successor holds the tabs")
        XCTAssertFalse(successor === owner)
        waitFor("all refused as they run") { self.journal(session, refused) == 3 }
        XCTAssertTrue(navigation.tabOwner === successor)
        // Retiring the tabs empties the old stacks; the successor's Home stack holds the routes the router keeps
        XCTAssertEqual((navigation.tabStack(0) as? UINavigationController)?.viewControllers.count, 2, "Home keeps Detail")
    }

    /// An intent queued before its container left the tabs is refused, though
    /// the same container holds them again when it runs, as an app that keeps
    /// its container returns it from `tabContainer` once more.
    func testAnIntentQueuedBeforeItsContainerTookTheTabsAgainIsRefused() throws {
        let session = try fixture("contents-readopted")
        let navigation = session.presenter.navigationHost
        let owner = try XCTUnwrap(navigation.tabOwner)
        goBack(owner)
        // The container leaves the tabs and takes them again within the turn, as retiring and adopting it set them
        navigation.tabOwner = nil
        navigation.tabOwner = owner
        waitFor("refused as it runs") { self.journal(session, "hatch tabs: an intent refused: the container that sent it retired") == 1 }
        XCTAssertEqual(journal(session, nothingBeneath), 0, "the Back did not run at the root")
        XCTAssertTrue(navigation.tabOwner === owner)
    }

    /// Cold-launch `tabContainer` handoff (`replayTabs`) detaches stacks Exact's
    /// retired `UITabBarController` still held — on both the `viewControllers`
    /// and iOS 18 `UITab` (`builtTabs`) paths — before mounting the app's
    /// container, while preserving any stack the container already adopted
    /// synchronously inside `tabContainer`.
    func testColdLaunchTabContainerHandoffDetachesRetiredTabControllerAndClearsBuiltTabs() throws {
        for key in ["EXACT_FIXTURE_PLAN", "EXACT_SEARCH_TAB_FORMS_PLAN"] {
            // Lazy split container: mounts stacks in viewDidLoad() during mount(owned, ...),
            // leaving any remaining stack unmounted until selected later.
            let lazyStub = TabContainerStub()
            var observedParentsInViewDidLoad: [UIViewController?] = []
            var observedTabOwnersInViewDidLoad: [UITabBarController?] = []
            lazyStub.makeContainer = { controllers in
                LazySplitTabContainer(controllers) { parents, tabOwners in
                    observedParentsInViewDidLoad = parents
                    observedTabOwnersInViewDidLoad = tabOwners
                }
            }
            let (lazySession, retiredLazy) = try coldLaunchFixture(key, natives: lazyStub)
            let lazyNav = lazySession.presenter.navigationHost
            let lazyStacks = lazyNav.tabPanels.compactMap { lazyNav.tabStacks[$0] }
            XCTAssertGreaterThanOrEqual(lazyStacks.count, 2, "\(key): fixture has at least two tabs")
            XCTAssertEqual(observedParentsInViewDidLoad.count, lazyStacks.count, "\(key): viewDidLoad ran on mount")
            XCTAssertTrue(observedParentsInViewDidLoad.allSatisfy { $0 == nil },
                          "\(key): stacks must be detached from Exact's retired tab controller before mounting the app's container")
            XCTAssertTrue(observedTabOwnersInViewDidLoad.allSatisfy { $0 == nil },
                          "\(key): stacks must not remain attached to Exact's retired UITabBarController via UITab before mounting")
            XCTAssertTrue(lazyNav.builtTabs.isEmpty, "\(key): builtTabs must be cleared after tabContainer handoff")
            XCTAssertNil(retiredLazy.value, "\(key): Exact's retired TabController must deallocate after handoff")
            let lazyOwner = try XCTUnwrap(lazyNav.tabOwner as? LazySplitTabContainer)
            XCTAssertTrue(lazyOwner.split.viewController(for: .primary) === lazyStacks[0], "\(key): split primary mounted cleanly")
            XCTAssertTrue(lazyOwner.split.viewController(for: .secondary) === lazyStacks[1], "\(key): split secondary mounted cleanly")
            for unmounted in lazyStacks.dropFirst(2) {
                XCTAssertNil(unmounted.parent, "\(key): unmounted lazy stack must have no foreign parent")
            }
            lazySession.destroy()
            sessions.removeAll { $0 === lazySession }

            // Lazy iOS 18 UITab container: builds its child UITabBarController with setTabs([UITab])
            // in viewDidLoad() during mount(owned, ...), proving Exact detached both parent and UITab
            // ownership before mounting.
            if #available(iOS 18.0, *) {
                let uiTabStub = TabContainerStub()
                var observedParentsInViewDidLoad: [UIViewController?] = []
                var observedTabsInViewDidLoad: [UITab?] = []
                uiTabStub.makeContainer = { controllers in
                    LazyUITabsContainer(controllers) { parents, tabs in
                        observedParentsInViewDidLoad = parents
                        observedTabsInViewDidLoad = tabs
                    }
                }
                let (uiTabSession, retiredUITab) = try coldLaunchFixture(key, natives: uiTabStub)
                let uiTabNav = uiTabSession.presenter.navigationHost
                let uiTabOwner = try XCTUnwrap(uiTabNav.tabOwner as? LazyUITabsContainer)
                let uiTabStacks = uiTabNav.tabPanels.compactMap { uiTabNav.tabStacks[$0] }
                XCTAssertEqual(observedParentsInViewDidLoad.count, uiTabStacks.count, "\(key): UITab container viewDidLoad ran on mount")
                XCTAssertTrue(observedParentsInViewDidLoad.allSatisfy { $0 == nil }, "\(key): stacks must have parent == nil before UITab container mounts")
                XCTAssertTrue(observedTabsInViewDidLoad.allSatisfy { $0 == nil }, "\(key): stacks must have tab == nil before UITab container mounts")
                XCTAssertEqual(uiTabOwner.tabs.tabs.count, uiTabStacks.count, "\(key): app UITabBarController owns every UITab")
                XCTAssertTrue(uiTabStacks[0].parent === uiTabOwner.tabs, "\(key): selected stack mounts cleanly into app UITab")
                XCTAssertTrue(uiTabStacks[0].tab?.tabBarController === uiTabOwner.tabs, "\(key): selected stack's UITab belongs to app UITabBarController")
                XCTAssertTrue(uiTabNav.builtTabs.isEmpty, "\(key): builtTabs must be cleared after UITab container handoff")
                XCTAssertNil(retiredUITab.value, "\(key): Exact's retired TabController must deallocate after UITab handoff")
                uiTabSession.destroy()
                sessions.removeAll { $0 === uiTabSession }
            }

            // Partial synchronous handoff: adopts the first stack inside tabContainer(_:)
            // and mounts the remaining stacks lazily in viewDidLoad().
            let partialStub = TabContainerStub()
            var partialParentsInViewDidLoad: [UIViewController?] = []
            partialStub.makeContainer = { controllers in
                PartialSyncTabContainer(controllers) { parents in partialParentsInViewDidLoad = parents }
            }
            let (partialSession, retiredPartial) = try coldLaunchFixture(key, natives: partialStub)
            let partialNav = partialSession.presenter.navigationHost
            let partialOwner = try XCTUnwrap(partialNav.tabOwner as? PartialSyncTabContainer)
            let partialStacks = partialNav.tabPanels.compactMap { partialNav.tabStacks[$0] }
            XCTAssertTrue((partialParentsInViewDidLoad.first ?? nil) === partialOwner,
                          "\(key): stack adopted synchronously inside tabContainer must stay parented to the app's container")
            XCTAssertTrue(partialParentsInViewDidLoad.dropFirst().allSatisfy { $0 == nil },
                          "\(key): stacks not yet adopted inside tabContainer must be detached before viewDidLoad")
            XCTAssertTrue(partialStacks.allSatisfy { $0.parent === partialOwner },
                          "\(key): all stacks belong to the app's container after viewDidLoad")
            partialStacks[0].title = "Updated"
            partialStacks[0].tabBarItem.badgeValue = "1"
            XCTAssertTrue(partialNav.builtTabs.isEmpty, "\(key): builtTabs must be cleared after partial synchronous handoff")
            XCTAssertNil(retiredPartial.value, "\(key): Exact's retired TabController must deallocate after partial handoff")
            partialSession.destroy()
            sessions.removeAll { $0 === partialSession }

            // Full synchronous UITabBarController handoff: adopts all stacks synchronously inside
            // tabContainer(_:) via setViewControllers. Retiring Exact's container must keep them intact.
            let syncBarStub = TabContainerStub()
            syncBarStub.makeContainer = { controllers in
                let bar = UITabBarController()
                bar.setViewControllers(controllers, animated: false)
                bar.loadViewIfNeeded()
                return bar
            }
            let (syncBarSession, retiredSyncBar) = try coldLaunchFixture(key, natives: syncBarStub)
            let syncBarNav = syncBarSession.presenter.navigationHost
            let syncBarOwner = try XCTUnwrap(syncBarNav.tabOwner as? UITabBarController)
            let syncBarStacks = syncBarNav.tabPanels.compactMap { syncBarNav.tabStacks[$0] }
            XCTAssertEqual(syncBarOwner.viewControllers?.count, syncBarStacks.count,
                           "\(key): synchronous UITabBarController keeps all adopted stacks")
            XCTAssertTrue(syncBarStacks.allSatisfy { $0.parent === syncBarOwner },
                          "\(key): synchronous UITabBarController keeps ownership of every stack")
            XCTAssertTrue(syncBarStacks[0].view.isDescendant(of: syncBarOwner.view),
                          "\(key): synchronous UITabBarController keeps selected stack view mounted")
            syncBarStacks[0].title = "Updated"
            syncBarStacks[0].tabBarItem.badgeValue = "2"
            XCTAssertTrue(syncBarNav.builtTabs.isEmpty, "\(key): builtTabs must be cleared after synchronous UITabBarController handoff")
            XCTAssertNil(retiredSyncBar.value, "\(key): Exact's retired TabController must deallocate after synchronous handoff")
            syncBarSession.destroy()
            sessions.removeAll { $0 === syncBarSession }

            // Declined tabContainer (returns nil): Exact preserves its tab controller, UITab
            // object identities, visible selection, and any `tabs` hatch customizations.
            let declineStub = TabContainerStub()
            declineStub.onTabs = { controller, event in
                guard event == 0, let bar = controller as? UITabBarController else { return }
                bar.tabBar.barTintColor = .systemPurple
                if #available(iOS 18.0, *), let first = bar.tabs.first {
                    first.badgeValue = "9"
                }
            }
            declineStub.makeContainer = { _ in nil }
            let (declinedSession, originalFirstTab) = try coldLaunchDeclinedFixture(key, natives: declineStub)
            let declinedNav = declinedSession.presenter.navigationHost
            let kept = try XCTUnwrap(declinedNav.tabController, "\(key): declined handoff keeps Exact's TabController")
            let keptStacks = declinedNav.tabPanels.compactMap { declinedNav.tabStacks[$0] }
            XCTAssertEqual(kept.tabBar.barTintColor, .systemPurple, "\(key): tabs hatch barTintColor survives declined handoff")
            XCTAssertNotNil(kept.tabBar.selectedItem, "\(key): declined handoff preserves visible tabBar.selectedItem")
            XCTAssertEqual(kept.tabBar.selectedItem, kept.tabBar.items?[kept.selectedIndex], "\(key): selectedItem matches selectedIndex")
            if #available(iOS 18.0, *), !kept.tabs.isEmpty {
                XCTAssertEqual(declinedNav.builtTabs.count, keptStacks.count, "\(key): builtTabs preserved on declined handoff")
                XCTAssertTrue(kept.tabs.first === originalFirstTab, "\(key): UITab identity preserved across declined handoff")
                XCTAssertEqual(kept.tabs.first?.badgeValue, "9", "\(key): UITab hatch property survives declined handoff")
            } else {
                XCTAssertEqual(kept.viewControllers?.count, keptStacks.count, "\(key): viewControllers preserved on declined handoff")
            }
            declinedSession.destroy()
            sessions.removeAll { $0 === declinedSession }
        }
    }

    private func coldLaunchDeclinedFixture(_ key: String, natives: TabContainerStub) throws -> (ExactSession, AnyObject?) {
        let env = ProcessInfo.processInfo.environment
        let plan = try Data(contentsOf: URL(fileURLWithPath: try XCTUnwrap(env[key], "build.mjs --test --ios compiles \(key)")))
        let previousMake = NativeModuleLink.make
        NativeModuleLink.make = { natives }
        let session = ExactApp.shared.makeSession(label: "decline-\(key)")
        NativeModuleLink.make = previousMake
        sessions.append(session)
        let view = ExactView(session: session)
        let host = UIViewController()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        let frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: frame)
        window.frame = frame
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        self.window = window
        XCTAssertNil(session.boot(plan: plan, size: frame.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        let navigation = session.presenter.navigationHost
        waitFor("\(key): Exact's own tab controller mounted before declined handoff") {
            navigation.tabController?.viewIfLoaded?.window != nil
        }
        // Hold a strong reference to an existing UITab across replayTabs() to verify declined
        // handoff keeps the original UITab instances intact rather than recreating them.
        let originalFirstTab: AnyObject? = if #available(iOS 18.0, *) { navigation.tabController?.tabs.first } else { nil }
        natives.connect()
        waitFor("\(key): tabContainer asked and declined") {
            navigation.tabContainerAsked && navigation.tabController != nil
        }
        window.layoutIfNeeded()
        return (session, originalFirstTab)
    }

    private func coldLaunchFixture(_ key: String, natives: TabContainerStub) throws -> (ExactSession, WeakBox<UITabBarController>) {
        let env = ProcessInfo.processInfo.environment
        let plan = try Data(contentsOf: URL(fileURLWithPath: try XCTUnwrap(env[key], "build.mjs --test --ios compiles \(key)")))
        let previousMake = NativeModuleLink.make
        NativeModuleLink.make = { natives }
        let session = ExactApp.shared.makeSession(label: "cold-\(key)")
        NativeModuleLink.make = previousMake
        sessions.append(session)
        let navigation = session.presenter.navigationHost
        let retired: WeakBox<UITabBarController> = autoreleasepool {
            let view = ExactView(session: session)
            let host = UIViewController()
            let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
            let frame = CGRect(x: 0, y: 0, width: 402, height: 874)
            let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: frame)
            window.frame = frame
            window.rootViewController = host
            window.makeKeyAndVisible()
            host.view.addSubview(view)
            self.window = window
            XCTAssertNil(session.boot(plan: plan, size: frame.size).error)
            view.frame = host.view.bounds
            view.layoutIfNeeded()
            waitFor("\(key): Exact's own tab controller mounted at cold launch") {
                navigation.tabController?.viewIfLoaded?.window != nil
            }
            return WeakBox(navigation.tabController)
        }
        autoreleasepool {
            natives.connect()
        }
        waitFor("\(key): app container took ownership in replayTabs") {
            navigation.tabController == nil && navigation.tabOwner?.viewIfLoaded?.window != nil
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        return (session, retired)
    }

    private let nothingBeneath = "tabs: back() refused: nothing is beneath the top of the stack in front"

    /// Detail pushed on Home's stack, and the push settled.
    private func pushDetail(_ session: ExactSession, _ home: UINavigationController) throws {
        try tapNode(session, "detail")
        waitFor("Detail is pushed") { home.viewControllers.count == 2 && !session.presenter.navigationHost.inTransition }
    }

    /// The container's Back, and that Exact queued it.
    private func goBack(_ owner: UIViewController, file: StaticString = #filePath, line: UInt = #line) {
        owner.perform(Selector(("goBack")))
        XCTAssertEqual(owner.value(forKey: "intentTaken") as? Bool, true, "queued", file: file, line: line)
    }

    /// The fixture container's segmented control.
    private func segmentedControl(_ owner: UIViewController) throws -> UISegmentedControl {
        try XCTUnwrap(owner.view.subviews.compactMap { $0 as? UISegmentedControl }.first)
    }

    private func fixture(_ label: String) throws -> ExactSession {
        let env = ProcessInfo.processInfo.environment
        let plan = try Data(contentsOf: URL(fileURLWithPath: try XCTUnwrap(env["EXACT_FIXTURE_PLAN"], "build.mjs --test --ios compiles EXACT_FIXTURE_PLAN")))
        let session = ExactApp.shared.makeSession(label: label)
        sessions.append(session)
        let view = ExactView(session: session)
        let host = UIViewController()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        let frame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: frame)
        window.frame = frame
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        self.window = window
        XCTAssertNil(session.boot(plan: plan, size: frame.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        session.nativeViews!.installArtifact(try XCTUnwrap(env["EXACT_FIXTURE_MODULE"], "build.mjs --test --ios builds the fixture's module"))
        waitFor("the app's container holds the tabs") {
            let navigation = session.presenter.navigationHost
            return navigation.tabController == nil && navigation.tabOwner?.viewIfLoaded?.window != nil
                && navigation.primaryNavigation?.viewIfLoaded?.window != nil && !Agent(session: session).nativeInFlight()
        }
        return session
    }

    /// How many lines of the session's journal hold `line`.
    private func journal(_ session: ExactSession, _ line: String) -> Int {
        session.agent(#"{"op":"logs","since":0}"#).components(separatedBy: line).count - 1
    }
}

private final class WeakBox<T: AnyObject> {
    weak var value: T?
    init(_ value: T?) { self.value = value }
}

@available(iOS 18.0, *)
private final class LazyUITabsContainer: UIViewController {
    let tabs = UITabBarController()
    private let stacks: [UIViewController]
    private let onLoad: ([UIViewController?], [UITab?]) -> Void
    init(_ stacks: [UIViewController], onLoad: @escaping ([UIViewController?], [UITab?]) -> Void) {
        self.stacks = stacks
        self.onLoad = onLoad
        super.init(nibName: nil, bundle: nil)
    }
    required init?(coder: NSCoder) { nil }
    override func viewDidLoad() {
        super.viewDidLoad()
        onLoad(stacks.map(\.parent), stacks.map(\.tab))
        let made = stacks.enumerated().map { index, stack in
            UITab(title: "Tab \(index)", image: nil, identifier: "app-tab-\(index)") { _ in stack }
        }
        tabs.setTabs(made, animated: false)
        if let first = made.first { tabs.selectedTab = first }
        addChild(tabs)
        tabs.view.frame = view.bounds
        tabs.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(tabs.view)
        tabs.didMove(toParent: self)
    }
}

private final class LazySplitTabContainer: UIViewController {
    let stacks: [UIViewController]
    let split = UISplitViewController(style: .doubleColumn)
    private let onLoad: ([UIViewController?], [UITabBarController?]) -> Void

    init(_ stacks: [UIViewController], onLoad: @escaping ([UIViewController?], [UITabBarController?]) -> Void) {
        self.stacks = stacks
        self.onLoad = onLoad
        super.init(nibName: nil, bundle: nil)
        split.preferredSplitBehavior = .tile
        split.traitOverrides.horizontalSizeClass = .regular
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        let tabOwners: [UITabBarController?] = stacks.map { vc in
            if #available(iOS 18.0, *) { return vc.tab?.tabBarController }
            return nil
        }
        onLoad(stacks.map(\.parent), tabOwners)
        if stacks.count >= 2 {
            split.setViewController(stacks[0], for: .primary)
            split.setViewController(stacks[1], for: .secondary)
        }
        addChild(split)
        split.view.frame = view.bounds
        split.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(split.view)
        split.didMove(toParent: self)
    }
}

private final class PartialSyncTabContainer: UIViewController {
    let stacks: [UIViewController]
    private let onLoad: ([UIViewController?]) -> Void

    init(_ stacks: [UIViewController], onLoad: @escaping ([UIViewController?]) -> Void) {
        self.stacks = stacks
        self.onLoad = onLoad
        super.init(nibName: nil, bundle: nil)
        if let first = stacks.first {
            addChild(first)
            first.didMove(toParent: self)
        }
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        onLoad(stacks.map(\.parent))
        for stack in stacks {
            if stack.parent !== self { addChild(stack) }
            stack.view.frame = view.bounds
            view.addSubview(stack.view)
            stack.didMove(toParent: self)
        }
    }
}

private final class TabContainerStub: NativeModuleHosting {
    var onTabs: ((AnyObject?, UInt32) -> Void)?
    var makeContainer: (([UIViewController]) -> UIViewController?)?
    private(set) var hatchesConnected = false
    weak var session: ExactSession?
    var diagnostics: (any HatchDiagnosing)? { nil }
    var hatchIncarnation: UInt32 { 1 }
    var isEmpty: Bool { false }
    var hasAppModule: Bool { true }
    var onHatchesConnected: (() -> Void)?
    var activationQueued: Bool { false }
    var quitWorkPending: Bool { false }
    var ownsWindow = false
    var ownsProcess = false
    func artifactFailure() -> String? { nil }
    var firstFrameTags: Set<String> { [] }
    var holds: ((NodeView) -> Bool)?
    var measured: ((String, TimeInterval) -> Void)?
    func installAppModule() {}
    func prepareAppModule() {}
    func connect() {
        hatchesConnected = true
        onHatchesConnected?()
    }
    func activateAfterCommit(_ live: @escaping () -> Bool) {}
    func loadIfNeeded() {}
    func endViewBindings() {}
    func destroyModule() {}
    func sessionViewChanged() {}
    func willQuit() {}
    func formaMoved() {}
    func imageEntry() -> (UnsafeMutableRawPointer, PackageImageFn)? { nil }
    func authenticator() -> (UnsafeMutableRawPointer, PresenceAuthenticateFn)? { nil }
    func hatchSeq(_ seq: UInt64) {}
    func resetHatchClock() {}
    func beginHatchCommand() {}
    func refreshHatchClock(at now: Double) -> String? { nil }
    var hatchNextAfter: Double? { nil }
    var hatchNextInstant: Double? { nil }
    func fireHatchClock(at now: Double) -> String? { nil }
    func hatchesPresented(_ now: Double) -> Bool { false }
    var liveTickets: Int { 0 }
    func scopesChanged() {}
    func flushScopes() {}
    func windowLeaving(_ window: FocusWindow?) {}
    var hasTabHatches: Bool { hatchesConnected }
    func tabsHatch(_ controller: AnyObject?, event: UInt32, index: Int) { onTabs?(controller, event) }
    func tabContainerHatch(names: [String], nodes: [UInt32], selected: Int, controllers: [AnyObject]) -> AnyObject? {
        makeContainer?(controllers.compactMap { $0 as? UIViewController })
    }
    func tabNodesChanged(_ nodes: [UInt32]) {}
    func navigationHatch(_ controller: AnyObject, built: Bool, showsBar: Bool, label: String) -> Bool { showsBar }
    func routeHatch(_ event: RouteHatchEvent, controller: AnyObject, navigation: AnyObject?, scroll: AnyObject?, key: String, dataset: String?) {}
    func toolbarHatch(_ toolbar: AnyObject, window: AnyObject) {}
    func create(owner: NodeView) {}
    func update(_ owner: NodeView) {}
    func syncSafeArea(_ owner: NodeView, terms: ScrollTerms?) {}
    func destroy(id: UInt32) {}
    func laidOut(_ owner: NodeView) {}
    func release(_ owner: NodeView) {}
    func recycleFar(hide: CGFloat, release: CGFloat, _ distance: (NodeView) -> CGFloat?) -> [NodeView] { [] }
    var snapshotViews: [UInt32: NativePlatformView] { [:] }
    func snapshots() -> [UInt32: NativeImage] { [:] }
    func decorate(_ tree: [String: Any]) -> [String: Any] { tree }
    func redrawForCapture() {}
    var observation: [String: Any] { [:] }
    func speaksForItself(_ owner: NodeView) -> Bool { false }
    func declined(_ owner: NodeView, at point: CGPoint, with event: UIEvent?) -> Bool { false }
    func refreshWorldGeometry() {}
    var hasScreens: Bool { false }
    func setScreensMounted(_ mounted: Bool, in subtree: UIView) {}
    func prepareScreenMove(_ subtree: UIView, into container: UIView) -> (() -> Void)? { nil }
    func retryWaitingScreens(in subtree: NodeView) {}
    func moved(_ subtree: NodeView) {}
    func leaving(_ subtree: NodeView) {}
    func resize(_ owner: NodeView, inAnimation resize: () -> Void) { resize() }
}
#endif
