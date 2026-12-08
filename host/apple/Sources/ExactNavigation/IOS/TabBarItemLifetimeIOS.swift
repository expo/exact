// Protects retained `UITabBarItem`s across `UITabBarController` and standalone
// `UITabBar` teardown so later `title`/`badgeValue` writes never hit UIKit's
// dangling unowned bar reference (`swift_abortRetainUnowned` on iOS 27.2).
#if os(iOS) || os(tvOS)
import ObjectiveC
import UIKit

private final class WeakTabBarItemBox {
    weak var item: UITabBarItem?
    init(_ item: UITabBarItem) { self.item = item }
}

private final class RetiredTabBarsBox {
    var bars: [UITabBar] = []
}

/// Keeps still-live `UITabBarItem`s crash-free once an owning container deallocates:
/// follows moved standalone bars via their responder chain, anchors detached plain bars
/// without disturbing another live bar, and rebinds subclass bars onto a fresh plain
/// empty `UITabBar` so caching subclasses deallocate with no retain cycle.
private final class RetiredTabBarDeallocGuard {
    let bar: UITabBar
    var items: [WeakTabBarItemBox]

    init(bar: UITabBar, items: [UITabBarItem]) {
        self.bar = bar
        self.items = items.map(WeakTabBarItemBox.init)
    }

    func merge(_ additions: [UITabBarItem]) {
        items.removeAll { $0.item == nil }
        var seen = Set(items.compactMap(\.item).map(ObjectIdentifier.init))
        for item in additions where seen.insert(ObjectIdentifier(item)).inserted {
            items.append(WeakTabBarItemBox(item))
        }
    }

    deinit {
        let bar = self.bar
        let items = self.items
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                let live = items.compactMap(\.item)
                guard !live.isEmpty else { return }
                if bar.superview != nil || bar.window != nil,
                   let newOwner: AnyObject = bar.next.flatMap({
                       sequence(first: $0, next: \.next).first(where: { $0 is UIViewController })
                   }) ?? bar.superview ?? bar.window {
                    // The app moved this standalone `UITabBar` to another view or controller;
                    // leave its items and selection untouched and follow its current owner.
                    NavigationHost.attachRetiredTabBarGuard(live, to: newOwner, bar: bar)
                    return
                }
                if type(of: bar) === UITabBar.self {
                    // Clear `bar` inside its own pool before checking weak `items` so items
                    // retained only by `bar` drop first without disturbing any other live bar.
                    autoreleasepool {
                        NavigationHost.clearDetachedTabBar(bar)
                    }
                    let stillLive = items.compactMap(\.item)
                    if !stillLive.isEmpty {
                        NavigationHost.anchorRetiredTabBar(bar, to: stillLive)
                    }
                } else {
                    NavigationHost.rebindRetiredTabBarItems(live)
                }
            }
        }
    }
}

private final class RetiredTabBarGuardBag {
    var guards: [RetiredTabBarDeallocGuard] = []

    func protect(_ items: [UITabBarItem], of bar: UITabBar) {
        if let existing = guards.first(where: { $0.bar === bar }) {
            existing.merge(items)
        } else {
            guards.append(RetiredTabBarDeallocGuard(bar: bar, items: items))
        }
    }
}

private nonisolated(unsafe) var retiredTabBarsKey: UInt8 = 0
private nonisolated(unsafe) var retiredTabBarGuardKey: UInt8 = 0

extension NavigationHost {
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

    static func clearDetachedTabBar(_ bar: UITabBar) {
        guard !(bar.delegate is UITabBarController), bar.window == nil else { return }
        if bar.selectedItem != nil { bar.selectedItem = nil }
        if bar.items?.isEmpty == false { bar.setItems(nil, animated: false) }
        bar.setNeedsLayout()
        bar.layoutIfNeeded()
    }

    /// Anchor a detached `UITabBar` onto `items` so its lifetime matches theirs without retaining
    /// any `UITabBarController` or stack. Measured on iOS 27.2 with `MallocScribble=1`: UIKit's
    /// `UITabBarItem` keeps an internal unowned reference to the `UITabBar` that last laid it out
    /// even after `setViewControllers([])` or `setTabs([])`, crashing with `SIGABRT`
    /// (`swift_abortRetainUnowned` inside `-[UITabBarItem _updateViewAndPositionItems:]`) on later
    /// `title`/`badgeValue` writes if that `UITabBar` deallocates first. Clearing both `selectedItem`
    /// and `items` once detached breaks any retain cycle so both `item` and `bar` deallocate once
    /// unreferenced. Remove once Apple fixes `UITabBarItem` to clear or weaken its bar reference on detach.
    static func anchorRetiredTabBar(_ bar: UITabBar, to items: [UITabBarItem]) {
        clearDetachedTabBar(bar)
        for item in items {
            let box = (objc_getAssociatedObject(item, &retiredTabBarsKey) as? RetiredTabBarsBox) ?? {
                let made = RetiredTabBarsBox()
                objc_setAssociatedObject(item, &retiredTabBarsKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
                return made
            }()
            if !box.bars.contains(where: { $0 === bar }) {
                box.bars.append(bar)
            }
        }
    }

    /// Rebind `items` onto a transient `UITabBar` across `body` so any dangling unowned bar reference
    /// left by a deallocated scratch `UITabBarController` during a declined `tabContainer` call is
    /// replaced before UIKit reads `tabBarItem` while restoring Exact's container. Measured on
    /// iOS 27.2 with `MallocScribble=1`: without rebinding first, `container.setTabs` traps in
    /// `swift_abortRetainUnowned` when the declined closure installed stacks into a local
    /// `UITabBarController` that deallocated before returning `nil`. Remove once Apple fixes
    /// `UITabBarItem`'s unowned bar reference on `UITabBarController` teardown.
    static func withReboundTabBarItems(_ items: [UITabBarItem], _ body: () -> Void) {
        guard !items.isEmpty else { return body() }
        let rebind = UITabBar()
        rebind.items = items
        rebind.layoutIfNeeded()
        rebind.selectedItem = nil
        rebind.items = nil
        body()
        anchorRetiredTabBar(rebind, to: items)
    }

    /// Rebind `items` onto a fresh plain `UITabBar`, clear it, and anchor it to `items` so
    /// app-owned bars (including subclasses caching displayed items) deallocate immediately
    /// without retain cycles or dangling unowned bar pointers.
    static func rebindRetiredTabBarItems(_ items: [UITabBarItem]) {
        guard !items.isEmpty else { return }
        let rebind = UITabBar()
        rebind.items = items
        rebind.layoutIfNeeded()
        anchorRetiredTabBar(rebind, to: items)
    }

    static func attachRetiredTabBarGuard(_ items: [UITabBarItem], to owner: AnyObject, bar: UITabBar) {
        guard !items.isEmpty else { return }
        let bag = (objc_getAssociatedObject(owner, &retiredTabBarGuardKey) as? RetiredTabBarGuardBag) ?? {
            let made = RetiredTabBarGuardBag()
            objc_setAssociatedObject(owner, &retiredTabBarGuardKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            return made
        }()
        bag.protect(items, of: bar)
    }

    /// Protect `items` against `bar` deallocating before `items` do. Anchors `bar`
    /// immediately only when `permanentlyCleared` is true (Exact's own cleared `TabController`, which
    /// is never reused) and `bar` already holds neither items nor a selection. For all other
    /// controllers (including app-owned `UITabBarController`s and custom containers hosting a
    /// standalone `UITabBar`), attaches a deallocation guard on `owner`.
    static func protectTabBarItems(_ items: [UITabBarItem], of controller: UITabBarController, permanentlyCleared: Bool = false) {
        protectTabBarItems(items, of: controller, bar: controller.tabBar, permanentlyCleared: permanentlyCleared)
    }

    static func protectTabBarItems(_ items: [UITabBarItem], of owner: UIViewController, bar: UITabBar, permanentlyCleared: Bool = false) {
        guard !items.isEmpty else { return }
        if permanentlyCleared && bar.items?.isEmpty != false && bar.selectedItem == nil {
            anchorRetiredTabBar(bar, to: items)
            return
        }
        attachRetiredTabBarGuard(items, to: owner, bar: bar)
    }

    /// Protect `items` across every `UITabBarController` and standalone `UITabBar` subview
    /// in `owner`'s controller and view hierarchy.
    static func protectTabBarItems(_ items: [UITabBarItem], in owner: UIViewController) {
        var controllers: [UIViewController] = []
        var pending = [owner]
        while let vc = pending.popLast() {
            controllers.append(vc)
            pending += vc.children
        }
        var seenBars = Set<ObjectIdentifier>()
        for vc in controllers {
            guard let tbc = vc as? UITabBarController else { continue }
            let bar = tbc.tabBar
            seenBars.insert(ObjectIdentifier(bar))
            var all = items
            if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
            protectTabBarItems(all, of: tbc, bar: bar)
        }
        for vc in controllers.reversed() {
            guard let rootView = vc.viewIfLoaded else { continue }
            var views = [rootView]
            while let view = views.popLast() {
                if let bar = view as? UITabBar, seenBars.insert(ObjectIdentifier(bar)).inserted {
                    var all = items
                    if let barItems = bar.items { mergeTabBarItems(barItems, into: &all) }
                    protectTabBarItems(all, of: vc, bar: bar)
                }
                views += view.subviews
            }
        }
    }
}
#endif
