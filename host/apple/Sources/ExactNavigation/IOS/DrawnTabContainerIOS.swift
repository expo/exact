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
    /// The child currently shown (has completed or begun its appearance transition while visible).
    private weak var presentedChild: UIViewController?
    /// A child with an open `beginAppearanceTransition(true)` awaiting `endAppearanceTransition()`.
    private weak var appearingChild: UIViewController?
    /// A child with an open `beginAppearanceTransition(false)` awaiting `endAppearanceTransition()`.
    private weak var disappearingChild: UIViewController?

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

    private func finishAppearing(for target: UIViewController? = nil) {
        guard let pending = appearingChild, target == nil || pending === target else { return }
        appearingChild = nil
        pending.endAppearanceTransition()
    }

    private func finishDisappearing(for target: UIViewController? = nil, keepViewIfSelected: Bool = true) {
        guard let pending = disappearingChild, target == nil || pending === target else { return }
        disappearingChild = nil
        if (!keepViewIfSelected || selectedViewController !== pending),
           let rootView = viewIfLoaded, pending.viewIfLoaded?.superview === rootView {
            pending.viewIfLoaded?.removeFromSuperview()
        }
        pending.endAppearanceTransition()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        finishDisappearing()
        finishAppearing()
        visible = true
        mountSelected()
        if let child = selectedViewController, child.parent === self {
            presentedChild = child
            appearingChild = child
            child.beginAppearanceTransition(true, animated: animated)
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        finishAppearing()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        finishAppearing()
        finishDisappearing()
        visible = false
        if let child = presentedChild ?? selectedViewController, child.parent === self {
            presentedChild = nil
            disappearingChild = child
            child.beginAppearanceTransition(false, animated: animated)
        }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        finishDisappearing(keepViewIfSelected: true)
    }

    func setViewControllers(_ next: [UIViewController], selected: Int) {
        let clamped = next.isEmpty ? 0 : max(0, min(selected, next.count - 1))
        let previous = presentedChild
        let previousOwned = previous?.parent === self
        for old in controllers where !next.contains(where: { $0 === old }) {
            finishAppearing(for: old)
            let alreadyDisappearing = disappearingChild === old
            let wasShowing = !alreadyDisappearing && visible && old === previous && old.parent === self
            if old === presentedChild { presentedChild = nil }
            if wasShowing {
                disappearingChild = old
                old.beginAppearanceTransition(false, animated: false)
            }
            if old.parent === self {
                old.willMove(toParent: nil)
                if old.parent === self {
                    if old.viewIfLoaded?.superview === viewIfLoaded { old.viewIfLoaded?.removeFromSuperview() }
                    if old.parent === self { old.removeFromParent() }
                }
            } else if let rootView = viewIfLoaded, old.viewIfLoaded?.superview === rootView {
                old.viewIfLoaded?.removeFromSuperview()
            }
            if disappearingChild === old {
                disappearingChild = nil
                old.endAppearanceTransition()
            }
        }
        for child in next where child.parent !== self {
            addChild(child)
            child.didMove(toParent: self)
        }
        controllers = next
        selectedIndex = clamped
        let current = selectedViewController
        if let previous, previous !== current, next.contains(where: { $0 === previous }) {
            finishAppearing(for: previous)
            presentedChild = nil
            let wasShowing = visible && previousOwned
            if wasShowing {
                disappearingChild = previous
                previous.beginAppearanceTransition(false, animated: false)
            }
            if disappearingChild === previous {
                finishDisappearing(for: previous, keepViewIfSelected: true)
            } else if !wasShowing, selectedViewController !== previous,
                      let rootView = viewIfLoaded, previous.viewIfLoaded?.superview === rootView {
                previous.viewIfLoaded?.removeFromSuperview()
            }
        } else if let pendingOut = disappearingChild {
            finishDisappearing(for: pendingOut, keepViewIfSelected: true)
        }
        if isViewLoaded {
            // Re-check selection after `previous`'s disappearance callbacks because `viewWillDisappear`
            // may synchronously select a third tab and already run its incoming transition.
            if selectedViewController === current, let current, current.parent === self {
                let showCurrent = visible && presentedChild !== current
                if showCurrent {
                    finishAppearing()
                    presentedChild = current
                    appearingChild = current
                    current.beginAppearanceTransition(true, animated: false)
                }
                mountSelected()
                if showCurrent {
                    finishAppearing(for: current)
                }
            }
        }
        refreshSystemChrome()
    }

    func select(_ index: Int) {
        guard controllers.indices.contains(index), index != selectedIndex else { return }
        let outgoing = presentedChild
        let outgoingOwned = outgoing?.parent === self
        selectedIndex = index
        let current = selectedViewController
        if let outgoing, outgoing !== current {
            finishAppearing(for: outgoing)
            presentedChild = nil
            let wasShowing = visible && outgoingOwned
            if wasShowing {
                disappearingChild = outgoing
                outgoing.beginAppearanceTransition(false, animated: false)
            }
            if disappearingChild === outgoing {
                finishDisappearing(for: outgoing, keepViewIfSelected: true)
            } else if !wasShowing, selectedViewController !== outgoing,
                      let rootView = viewIfLoaded, outgoing.viewIfLoaded?.superview === rootView {
                outgoing.viewIfLoaded?.removeFromSuperview()
            }
        } else if let pendingOut = disappearingChild {
            // A nested `select(_:)` triggered inside `outgoing.viewWillDisappear` closes the
            // already-begun disappearance before beginning any incoming appearance transition.
            finishDisappearing(for: pendingOut, keepViewIfSelected: true)
        }
        if isViewLoaded {
            if selectedViewController === current, let current, current.parent === self {
                let showCurrent = visible && presentedChild !== current
                if showCurrent {
                    finishAppearing()
                    presentedChild = current
                    appearingChild = current
                    current.beginAppearanceTransition(true, animated: false)
                }
                mountSelected()
                if showCurrent {
                    finishAppearing(for: current)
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
        finishAppearing()
        finishDisappearing(keepViewIfSelected: false)
        presentedChild = nil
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
                Self.rebindRetiredTabBarItems(mergeOfferedItems())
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
                Self.rebindRetiredTabBarItems(mergeOfferedItems())
                return nil
            }
            var hadUnpinned = false
            var unpinnedNewNavs: [UINavigationController] = []
            if #available(iOS 18.0, tvOS 18.0, *), navs.contains(where: { $0.tab != nil }) {
                detachForeignTabAssociations(navs, excluding: nil)
                guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
                    Self.rebindRetiredTabBarItems(mergeOfferedItems())
                    return nil
                }
                for (panel, nav) in zip(tabPanels, navs) where nav.tab != nil {
                    guard let entry = unpinSingleStack(panel: panel, old: nav, expectedGen: installGen) else {
                        if tabHandoff.generation != installGen || tabOwner !== retiring {
                            Self.rebindRetiredTabBarItems(mergeOfferedItems())
                            return nil
                        }
                        continue
                    }
                    retireUnpinnedOriginal(entry)
                    guard tabOwner === retiring, self.container === root, tabHandoff.generation == installGen else {
                        Self.rebindRetiredTabBarItems(mergeOfferedItems())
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
            Self.rebindRetiredTabBarItems(rebindItems)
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
        var reconciledBarIDs = Set<ObjectIdentifier>()
        if tabOwnerTerm == term, tabOwner === owned, presenter.session != nil {
            reconciledBarIDs = Self.reconcileAcceptedHandoffItems(priorItems, in: owned, stacks: tabPanels.compactMap { tabStacks[$0] })
        } else {
            Self.rebindRetiredTabBarItems(priorItems)
        }
        return TabContainerHandoff(owned: owned, retiring: retiring, parent: parent, root: root,
                                   heldInMore: false, offeredSelected: offeredSelected,
                                   offeredTabNodes: offeredTabNodes, unpinnedFreshNavs: [],
                                   reconciledBarIDs: reconciledBarIDs, term: term)
    }
}
#endif
