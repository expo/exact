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
    /// Monotonic epoch incremented on each container transition so re-entrant callbacks supersede outer calls.
    private var transitionEpoch: UInt64 = 0
    /// The child whose view is currently mounted in `self.view` (whether visible or offscreen).
    private weak var mountedChild: UIViewController?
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
        let removeIfNeeded = {
            if (!keepViewIfSelected || self.selectedViewController !== pending),
               let rootView = self.viewIfLoaded, pending.viewIfLoaded?.superview === rootView {
                pending.viewIfLoaded?.removeFromSuperview()
                if self.mountedChild === pending { self.mountedChild = nil }
            }
        }
        removeIfNeeded()
        pending.endAppearanceTransition()
        // Re-check after `viewDidDisappear` in case a callback switched tabs while offscreen.
        removeIfNeeded()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        finishDisappearing()
        finishAppearing()
        visible = true
        transitionEpoch &+= 1
        let epoch = transitionEpoch
        mountSelected()
        guard transitionEpoch == epoch else { return }
        if let child = selectedViewController, child.parent === self, presentedChild !== child {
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
        transitionEpoch &+= 1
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
        let previous = presentedChild ?? mountedChild
        let previousWasVisible = presentedChild != nil && previous?.parent === self
        transitionEpoch &+= 1
        let epoch = transitionEpoch
        for old in controllers where !next.contains(where: { $0 === old }) {
            finishAppearing(for: old)
            guard transitionEpoch == epoch else { return }
            let alreadyDisappearing = disappearingChild === old
            let wasShowing = !alreadyDisappearing && visible && old === presentedChild && old.parent === self
            if old === presentedChild { presentedChild = nil }
            if wasShowing {
                disappearingChild = old
                old.beginAppearanceTransition(false, animated: false)
                guard transitionEpoch == epoch else { return }
            }
            if old.parent === self {
                old.willMove(toParent: nil)
                if old.parent === self {
                    if old.viewIfLoaded?.superview === viewIfLoaded { old.viewIfLoaded?.removeFromSuperview() }
                    if mountedChild === old { mountedChild = nil }
                    if old.parent === self { old.removeFromParent() }
                }
            } else if let rootView = viewIfLoaded, old.viewIfLoaded?.superview === rootView {
                old.viewIfLoaded?.removeFromSuperview()
                if mountedChild === old { mountedChild = nil }
            }
            if disappearingChild === old {
                disappearingChild = nil
                old.endAppearanceTransition()
                guard transitionEpoch == epoch else { return }
            }
        }
        for child in next where child.parent !== self {
            addChild(child)
            child.didMove(toParent: self)
            guard transitionEpoch == epoch else { return }
        }
        controllers = next
        selectedIndex = clamped
        let outgoing = previous.flatMap { prev in next.contains(where: { $0 === prev }) ? prev : nil }
        transitionSelection(from: outgoing, outgoingWasVisible: previousWasVisible, to: selectedViewController, epoch: epoch)
    }

    func select(_ index: Int) {
        guard controllers.indices.contains(index), index != selectedIndex else { return }
        let outgoing = presentedChild ?? mountedChild
        let outgoingWasVisible = presentedChild != nil && outgoing?.parent === self
        transitionEpoch &+= 1
        let epoch = transitionEpoch
        selectedIndex = index
        transitionSelection(from: outgoing, outgoingWasVisible: outgoingWasVisible, to: selectedViewController, epoch: epoch)
    }

    private func transitionSelection(from outgoing: UIViewController?, outgoingWasVisible: Bool,
                                     to current: UIViewController?, epoch: UInt64) {
        if let outgoing, outgoing !== current {
            finishAppearing(for: outgoing)
            guard transitionEpoch == epoch else { return }
            if presentedChild === outgoing { presentedChild = nil }
            let wasShowing = visible && outgoingWasVisible && outgoing.parent === self
            if wasShowing {
                disappearingChild = outgoing
                outgoing.beginAppearanceTransition(false, animated: false)
                guard transitionEpoch == epoch else { return }
            }
            if disappearingChild === outgoing {
                finishDisappearing(for: outgoing, keepViewIfSelected: true)
                guard transitionEpoch == epoch else { return }
            } else if !wasShowing, selectedViewController !== outgoing,
                      let rootView = viewIfLoaded, outgoing.viewIfLoaded?.superview === rootView {
                outgoing.viewIfLoaded?.removeFromSuperview()
                if mountedChild === outgoing { mountedChild = nil }
            }
        } else if let pendingOut = disappearingChild {
            // A nested `select(_:)` triggered inside `outgoing.viewWillDisappear` closes the
            // already-begun disappearance before beginning any incoming appearance transition.
            finishDisappearing(for: pendingOut, keepViewIfSelected: true)
            guard transitionEpoch == epoch else { return }
        }
        if isViewLoaded, selectedViewController === current, let current, current.parent === self {
            let showCurrent = visible && presentedChild !== current
            if showCurrent {
                finishAppearing()
                guard transitionEpoch == epoch else { return }
                presentedChild = current
                appearingChild = current
                current.beginAppearanceTransition(true, animated: false)
                guard transitionEpoch == epoch else { return }
            }
            mountSelected()
            guard transitionEpoch == epoch else { return }
            if showCurrent {
                finishAppearing(for: current)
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
        if let previous = mountedChild, previous !== child, disappearingChild !== previous,
           previous.viewIfLoaded?.superview === view {
            previous.viewIfLoaded?.removeFromSuperview()
        }
        if childView.superview !== view {
            childView.frame = view.bounds
            childView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            view.addSubview(childView)
        } else if childView.frame != view.bounds {
            childView.frame = view.bounds
        }
        mountedChild = child
    }

    func detachRemainingControllers() {
        transitionEpoch &+= 1
        finishAppearing()
        finishDisappearing(keepViewIfSelected: false)
        presentedChild = nil
        mountedChild = nil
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
        guard !tabContainerAsked, natives.hasTabContainerHatch, !tabHandoff.asking,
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
