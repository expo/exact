// Transient handoff state, snapshot, and identifier helpers for `tabContainer` handoff and recovery.
#if os(iOS) || os(tvOS)
import UIKit

/// Transient state for cold-launch `tabContainer` handoff, re-entrancy serialization,
/// and retired `UITabBarItem` protection (`NavigationTabsIOS.swift`, `TabsIOS.swift`).
struct TabHandoffState {
    var replaying = false
    var replayPending = false
    var asking = false
    var generation: UInt64 = 0
    var pendingAppContainer = false
    var suppressingSelection = false
    weak var detachingOwner: UIViewController?
    var redetachOwner = false
    /// Latest `(tabOwnerTerm, index)` already delivered to an app-owned container via `tabContainer`
    /// initial selection or `tabs` event 2 so `replayTabsOnce` never duplicates a selection already sent.
    var lastDeliveredTab: (term: Int, index: Int)?
    /// Non-nil while Exact's `UITab`s are transiently released during cold-launch handoff;
    /// holds the prior `builtSearch` index so re-entrant `sync()`/`checkTabs()`/`syncItems()`
    /// continue treating the container as `UITab`-backed.
    var detachedBuiltSearch: Int??
    /// Pre-handoff `UITabBarItem`s (including displaced originals) protected if handoff aborts via `retireTabs()`.
    var priorItems: [UITabBarItem] = []
    /// Stack controllers temporarily swapped out because a retained `UITab` kept `UIViewController.tab != nil`.
    var replacedPinnedStacks: [(panel: UInt32, original: UIViewController, replacement: UIViewController)] = []
}

extension NavigationHost {
    /// Return a stable, unique native `UITab.identifier` across a controller (`UITab.h` requires
    /// uniqueness): preserves unique authored identifiers (never consuming an ID reserved by another
    /// tab) and disambiguates collisions with `panelID`.
    static func uniqueTabIdentifier(_ raw: String, panelID: UInt32, used: inout Set<String>,
                                    reserved: Set<String> = []) -> String {
        if used.insert(raw).inserted { return raw }
        var candidate = "\(raw)#\(panelID)"
        var suffix = 2
        while used.contains(candidate) || reserved.contains(candidate) {
            candidate = "\(raw)#\(panelID)-\(suffix)"
            suffix += 1
        }
        used.insert(candidate)
        return candidate
    }

    @available(iOS 18.0, tvOS 18.0, *)
    struct BuiltTabSnapshot {
        weak var existing: UITab?
        let identifier: String
        let title: String
        let subtitle: String?
        let image: UIImage?
        let selectedImage: UIImage?
        let badgeValue: String?
        let isEnabled: Bool?
        let accessibilityIdentifier: String?
        let accessibilityLabel: String?
        let accessibilityAttributedLabel: NSAttributedString?
        let accessibilityHint: String?
        let accessibilityAttributedHint: NSAttributedString?
        let accessibilityValue: String?
        let accessibilityAttributedValue: NSAttributedString?
        let accessibilityLanguage: String?
        let accessibilityTraits: UIAccessibilityTraits
        let isAccessibilityElement: Bool
        let accessibilityElementsHidden: Bool
        let accessibilityViewIsModal: Bool
        let shouldGroupAccessibilityChildren: Bool
        let accessibilityRespondsToUserInteraction: Bool
        let accessibilityUserInputLabels: [String]?
        let accessibilityAttributedUserInputLabels: [NSAttributedString]?
        let accessibilityCustomActions: [UIAccessibilityCustomAction]?
        let accessibilityCustomRotors: [UIAccessibilityCustomRotor]?
        let isHidden: Bool
        let isHiddenByDefault: Bool
        let allowsHiding: Bool
        let preferredPlacement: UITab.Placement
        let userInfo: Any?
        #if os(iOS)
        let isSpringLoaded: Bool
        let automaticallyActivatesSearch: Bool?
        #endif

        init(_ tab: UITab) {
            existing = tab
            identifier = tab.identifier
            title = tab.title
            subtitle = tab.subtitle
            image = tab.image
            if #available(iOS 26.1, tvOS 26.1, *) { selectedImage = tab.selectedImage } else { selectedImage = nil }
            badgeValue = tab.badgeValue
            if #available(iOS 18.4, tvOS 18.4, *) { isEnabled = tab.isEnabled } else { isEnabled = nil }
            accessibilityIdentifier = tab.accessibilityIdentifier
            accessibilityLabel = tab.accessibilityLabel
            accessibilityAttributedLabel = tab.accessibilityAttributedLabel
            accessibilityHint = tab.accessibilityHint
            accessibilityAttributedHint = tab.accessibilityAttributedHint
            accessibilityValue = tab.accessibilityValue
            accessibilityAttributedValue = tab.accessibilityAttributedValue
            accessibilityLanguage = tab.accessibilityLanguage
            accessibilityTraits = tab.accessibilityTraits
            isAccessibilityElement = tab.isAccessibilityElement
            accessibilityElementsHidden = tab.accessibilityElementsHidden
            accessibilityViewIsModal = tab.accessibilityViewIsModal
            shouldGroupAccessibilityChildren = tab.shouldGroupAccessibilityChildren
            accessibilityRespondsToUserInteraction = tab.accessibilityRespondsToUserInteraction
            accessibilityUserInputLabels = tab.accessibilityUserInputLabels
            accessibilityAttributedUserInputLabels = tab.accessibilityAttributedUserInputLabels
            accessibilityCustomActions = tab.accessibilityCustomActions
            accessibilityCustomRotors = tab.accessibilityCustomRotors
            isHidden = tab.isHidden
            isHiddenByDefault = tab.isHiddenByDefault
            allowsHiding = tab.allowsHiding
            preferredPlacement = tab.preferredPlacement
            userInfo = tab.userInfo
            #if os(iOS)
            isSpringLoaded = tab.isSpringLoaded
            if #available(iOS 26.0, *), let search = tab as? UISearchTab {
                automaticallyActivatesSearch = search.automaticallyActivatesSearch
            } else {
                automaticallyActivatesSearch = nil
            }
            #endif
        }

        func apply(to tab: UITab) {
            tab.title = title
            tab.subtitle = subtitle
            tab.image = image
            if #available(iOS 26.1, tvOS 26.1, *) { tab.selectedImage = selectedImage }
            tab.badgeValue = badgeValue
            if #available(iOS 18.4, tvOS 18.4, *), let isEnabled { tab.isEnabled = isEnabled }
            tab.accessibilityIdentifier = accessibilityIdentifier
            if let attributed = accessibilityAttributedLabel { tab.accessibilityAttributedLabel = attributed }
            else { tab.accessibilityLabel = accessibilityLabel }
            if let attributed = accessibilityAttributedHint { tab.accessibilityAttributedHint = attributed }
            else { tab.accessibilityHint = accessibilityHint }
            if let attributed = accessibilityAttributedValue { tab.accessibilityAttributedValue = attributed }
            else { tab.accessibilityValue = accessibilityValue }
            tab.accessibilityLanguage = accessibilityLanguage
            tab.accessibilityTraits = accessibilityTraits
            tab.isAccessibilityElement = isAccessibilityElement
            tab.accessibilityElementsHidden = accessibilityElementsHidden
            tab.accessibilityViewIsModal = accessibilityViewIsModal
            tab.shouldGroupAccessibilityChildren = shouldGroupAccessibilityChildren
            tab.accessibilityRespondsToUserInteraction = accessibilityRespondsToUserInteraction
            if let attributed = accessibilityAttributedUserInputLabels { tab.accessibilityAttributedUserInputLabels = attributed }
            else { tab.accessibilityUserInputLabels = accessibilityUserInputLabels }
            tab.accessibilityCustomActions = accessibilityCustomActions
            tab.accessibilityCustomRotors = accessibilityCustomRotors
            tab.isHidden = isHidden
            tab.isHiddenByDefault = isHiddenByDefault
            tab.allowsHiding = allowsHiding
            tab.preferredPlacement = preferredPlacement
            tab.userInfo = userInfo
            #if os(iOS)
            tab.isSpringLoaded = isSpringLoaded
            if #available(iOS 26.0, *), let search = tab as? UISearchTab, let activates = automaticallyActivatesSearch {
                search.automaticallyActivatesSearch = activates
            }
            #endif
        }
    }
}
#endif
