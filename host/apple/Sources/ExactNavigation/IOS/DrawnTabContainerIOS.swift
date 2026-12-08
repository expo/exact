// Minimal tab container for drawn tablists (`appearance="none"`) with more than
// five tabs (expo/exact#2494), where `UITabBarController` would otherwise place
// tabs 5+ under `moreNavigationController` and add Back/Edit chrome.
#if os(iOS) || os(tvOS)
import UIKit
import ExactKit

final class DrawnTabContainer: UIViewController {
    private(set) var controllers: [UIViewController] = []
    private(set) var selectedIndex: Int = 0
    private var visible = false
    private weak var appearingChild: UIViewController?

    var selectedViewController: UIViewController? {
        controllers.indices.contains(selectedIndex) ? controllers[selectedIndex] : nil
    }

    override var shouldAutomaticallyForwardAppearanceMethods: Bool { false }

    #if os(iOS)
    override var childForStatusBarStyle: UIViewController? { selectedViewController }
    override var childForStatusBarHidden: UIViewController? { selectedViewController }
    override var childForHomeIndicatorAutoHidden: UIViewController? { selectedViewController }
    override var childForScreenEdgesDeferringSystemGestures: UIViewController? { selectedViewController }
    #endif

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear
        mountSelected()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        if let child = selectedViewController, child.parent === self, child.isViewLoaded, child.view.superview === view {
            child.view.frame = view.bounds
        }
    }

    private func finishPendingAppearance(for target: UIViewController? = nil) {
        guard let pending = appearingChild, target == nil || pending === target else { return }
        appearingChild = nil
        pending.endAppearanceTransition()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        finishPendingAppearance()
        visible = true
        mountSelected()
        if let child = selectedViewController, child.parent === self {
            appearingChild = child
            child.beginAppearanceTransition(true, animated: animated)
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        finishPendingAppearance()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        finishPendingAppearance()
        visible = false
        if let child = selectedViewController, child.parent === self {
            appearingChild = child
            child.beginAppearanceTransition(false, animated: animated)
        }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        finishPendingAppearance()
    }

    func setViewControllers(_ next: [UIViewController], selected: Int) {
        let clamped = next.isEmpty ? 0 : max(0, min(selected, next.count - 1))
        let previous = selectedViewController
        let previousOwned = previous?.parent === self
        for old in controllers where !next.contains(where: { $0 === old }) {
            finishPendingAppearance(for: old)
            let wasShowing = visible && old === previous && old.parent === self
            if wasShowing { old.beginAppearanceTransition(false, animated: false) }
            if old.parent === self {
                old.willMove(toParent: nil)
                if old.parent === self {
                    if old.viewIfLoaded?.superview === viewIfLoaded { old.viewIfLoaded?.removeFromSuperview() }
                    if old.parent === self { old.removeFromParent() }
                }
            } else if let rootView = viewIfLoaded, old.viewIfLoaded?.superview === rootView {
                old.viewIfLoaded?.removeFromSuperview()
            }
            if wasShowing { old.endAppearanceTransition() }
        }
        for child in next where child.parent !== self {
            addChild(child)
            child.didMove(toParent: self)
        }
        controllers = next
        selectedIndex = clamped
        let current = selectedViewController
        if let previous, previous !== current, next.contains(where: { $0 === previous }) {
            finishPendingAppearance(for: previous)
            let wasShowing = visible && previousOwned
            if wasShowing { previous.beginAppearanceTransition(false, animated: false) }
            if selectedViewController !== previous {
                if let rootView = viewIfLoaded, previous.viewIfLoaded?.superview === rootView {
                    previous.viewIfLoaded?.removeFromSuperview()
                }
                if wasShowing { previous.endAppearanceTransition() }
            }
        }
        if isViewLoaded {
            // Re-check selection after `previous`'s disappearance callbacks because `viewWillDisappear`
            // may synchronously select a third tab and already run its incoming transition.
            if selectedViewController === current {
                let showCurrent = visible && (current !== previous || !previousOwned) && current?.parent === self
                if showCurrent, let current {
                    appearingChild = current
                    current.beginAppearanceTransition(true, animated: false)
                }
                mountSelected()
                if showCurrent, let current {
                    finishPendingAppearance(for: current)
                }
            }
        }
        refreshSystemChrome()
    }

    func select(_ index: Int) {
        guard controllers.indices.contains(index), index != selectedIndex else { return }
        let previous = selectedViewController
        let previousOwned = previous?.parent === self
        selectedIndex = index
        let current = selectedViewController
        if let previous, previous !== current {
            finishPendingAppearance(for: previous)
            let wasShowing = visible && previousOwned
            if wasShowing { previous.beginAppearanceTransition(false, animated: false) }
            if selectedViewController !== previous {
                if let rootView = viewIfLoaded, previous.viewIfLoaded?.superview === rootView {
                    previous.viewIfLoaded?.removeFromSuperview()
                }
                if wasShowing { previous.endAppearanceTransition() }
            }
        }
        if isViewLoaded {
            if selectedViewController === current {
                let showCurrent = visible && current?.parent === self
                if showCurrent, let current {
                    appearingChild = current
                    current.beginAppearanceTransition(true, animated: false)
                }
                mountSelected()
                if showCurrent, let current {
                    finishPendingAppearance(for: current)
                }
            }
        }
        refreshSystemChrome()
    }

    private func mountSelected() {
        guard isViewLoaded, let child = selectedViewController, child.parent === self else { return }
        let childView = child.view!
        // Re-check selection and containment after loading `child.view` because `viewDidLoad`
        // may synchronously select another tab or reparent `child` into an app container.
        guard isViewLoaded, selectedViewController === child, child.parent === self else { return }
        if childView.superview !== view {
            childView.frame = view.bounds
            childView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            view.addSubview(childView)
        } else if childView.frame != view.bounds {
            childView.frame = view.bounds
        }
    }

    func detachRemainingControllers() {
        finishPendingAppearance()
        let remaining = controllers
        controllers = []
        selectedIndex = 0
        let rootView = viewIfLoaded
        for child in remaining where child.parent === self {
            child.willMove(toParent: nil)
            guard child.parent === self else { continue }
            if let rootView, child.viewIfLoaded?.superview === rootView { child.viewIfLoaded?.removeFromSuperview() }
            if child.parent === self { child.removeFromParent() }
        }
    }

    private func refreshSystemChrome() {
        #if os(iOS)
        setNeedsStatusBarAppearanceUpdate()
        setNeedsUpdateOfHomeIndicatorAutoHidden()
        setNeedsUpdateOfScreenEdgesDeferringSystemGestures()
        #endif
    }
}

extension NavigationHost {
    /// Offer a cold-launched or deferred `DrawnTabContainer` to `tabContainer`
    /// (six+ authored tabs with `appearance="none"`).
    func prepareDrawnTabContainerHandoff(_ retiring: DrawnTabContainer, natives: any NativeModuleHosting) -> TabContainerHandoff? {
        guard !tabContainerAsked, natives.hasTabHatches, !tabHandoff.asking,
              presenter.modalHost.routes.isEmpty, !presenter.modalHost.inTransition, presentedNavigations.isEmpty,
              let root = self.container, let tabs = NavigationTabs.of(root, presenter),
              let parent = retiring.parent else { return nil }
        let installGen = tabHandoff.generation
        let offeredNavs = tabPanels.compactMap { tabStacks[$0] }
        var priorItems = offeredNavs.compactMap(\.tabBarItem)
        tabHandoff.priorItems = priorItems
        tabContainerAsked = true
        releaseRowStacks()
        guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
            siblings.rowStacksHeld = false
            tabHandoff.priorItems = []
            return nil
        }
        let offeredSelected = routerTab
        let offeredTabNodes = tabs.tabs.map(\.id)
        let savedFirstResponder = Self.findFirstResponder(in: retiring.selectedViewController)
        let preAskSceneResponder = Self.findFirstResponderInScene(of: retiring.viewIfLoaded?.window)
        var owned: UIViewController?
        autoreleasepool {
            owned = askTabContainer(tabs, selected: offeredSelected)
        }
        func mergeOfferedItems() -> [UITabBarItem] {
            var all = priorItems
            Self.mergeTabBarItems(offeredNavs.compactMap(\.tabBarItem), into: &all)
            Self.mergeTabBarItems(tabPanels.compactMap { tabStacks[$0]?.tabBarItem }, into: &all)
            return all
        }
        guard let owned else {
            siblings.rowStacksHeld = false
            tabHandoff.priorItems = []
            guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
                Self.reconcileRetiredTabBarItems(mergeOfferedItems())
                return nil
            }
            let postAskResponder = Self.findFirstResponderInScene(of: retiring.viewIfLoaded?.window)
            let callbackResponder: UIResponder? = (postAskResponder != nil
                && postAskResponder !== preAskSceneResponder
                && !(postAskResponder is ExactView)) ? postAskResponder : nil
            let responderStolen = savedFirstResponder.map { !Self.responderIsDescendant($0, of: retiring.view) } == true
            let responderStillFocused = savedFirstResponder?.isFirstResponder == true
            var navs = tabPanels.compactMap { tabStacks[$0] }
            let hadStolen = detachStolenStacks(navs, in: retiring)
            guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
                Self.reconcileRetiredTabBarItems(mergeOfferedItems())
                return nil
            }
            var hadUnpinned = false
            var unpinnedNewNavs: [UINavigationController] = []
            if #available(iOS 18.0, tvOS 18.0, *), navs.contains(where: { $0.tab != nil }) {
                detachForeignTabAssociations(navs, excluding: nil)
                guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
                    Self.reconcileRetiredTabBarItems(mergeOfferedItems())
                    return nil
                }
                for (panel, nav) in zip(tabPanels, navs) where nav.tab != nil {
                    guard let entry = unpinSingleStack(panel: panel, old: nav, expectedGen: installGen) else {
                        if tabHandoff.generation != installGen || tabOwner !== retiring {
                            Self.reconcileRetiredTabBarItems(mergeOfferedItems())
                            return nil
                        }
                        continue
                    }
                    retireUnpinnedOriginal(entry)
                    guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
                        Self.reconcileRetiredTabBarItems(mergeOfferedItems())
                        return nil
                    }
                    unpinnedNewNavs.append(contentsOf: entry.replacementNavs)
                    hadUnpinned = true
                }
                if hadUnpinned { navs = tabPanels.compactMap { tabStacks[$0] } }
            }
            var rebindItems = priorItems
            Self.mergeTabBarItems(offeredNavs.compactMap(\.tabBarItem), into: &rebindItems)
            Self.mergeTabBarItems(navs.compactMap(\.tabBarItem), into: &rebindItems)
            Self.reconcileRetiredTabBarItems(rebindItems)
            guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen,
                  presenter.session != nil else { return nil }
            let selectedMissing = navs.indices.contains(routerTab)
                && navs[routerTab].viewIfLoaded?.isDescendant(of: retiring.view) != true
            let missingChild = navs.contains { $0.parent !== retiring }
            if hadStolen || hadUnpinned || selectedMissing || missingChild || retiring.controllers.count != navs.count {
                retiring.setViewControllers(navs, selected: routerTab)
                let responderToRestore = callbackResponder ?? ((responderStolen || responderStillFocused) ? savedFirstResponder : nil)
                if let responder = responderToRestore, !responder.isFirstResponder,
                   Self.responderWindow(responder) != nil, responder.canBecomeFirstResponder,
                   callbackResponder != nil || Self.responderIsDescendant(responder, of: retiring.view) {
                    responder.becomeFirstResponder()
                }
            }
            if !replayingHatches {
                for newNav in unpinnedNewNavs {
                    guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else { break }
                    prepareUnpinnedNav(newNav)
                }
            }
            return nil
        }
        tabHandoff.pendingAppContainer = true
        Self.protectDisplayedTabBars(in: owned, stacks: tabPanels.compactMap { tabStacks[$0] })
        guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: mergeOfferedItems(), stacks: offeredNavs)
            return nil
        }
        priorItems = mergeOfferedItems()
        tabHandoff.priorItems = priorItems
        detachFromParent(retiring)
        guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
            abortTabContainerHandoff(natives, discarding: owned, items: mergeOfferedItems(), stacks: offeredNavs)
            return nil
        }
        tabHandoff.priorItems = []
        tabOwner = owned
        tabHandoff.pendingAppContainer = false
        let term = tabOwnerTerm
        tabHandoff.lastDeliveredTab = (term, offeredSelected)
        retiring.detachRemainingControllers()
        if tabOwnerTerm == term, tabOwner === owned, presenter.session != nil {
            Self.reconcileAcceptedHandoffItems(priorItems, in: owned, stacks: tabPanels.compactMap { tabStacks[$0] })
        } else {
            Self.reconcileRetiredTabBarItems(priorItems)
        }
        return TabContainerHandoff(owned: owned, retiring: retiring, parent: parent, root: root,
                                   heldInMore: false, offeredSelected: offeredSelected,
                                   offeredTabNodes: offeredTabNodes, unpinnedFreshNavs: [], term: term)
    }
}
#endif
