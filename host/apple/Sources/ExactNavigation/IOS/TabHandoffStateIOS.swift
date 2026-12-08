// Snapshot and identifier helpers for `UITab`-backed cold-launch handoff and decline recovery.
#if os(iOS) || os(tvOS)
import UIKit

extension NavigationHost {
    /// Return a stable, unique native `UITab.identifier` across a controller (`UITab.h` requires
    /// uniqueness): preserves unique authored identifiers and disambiguates collisions with `panelID`.
    static func uniqueTabIdentifier(_ raw: String, panelID: UInt32, used: inout Set<String>) -> String {
        if used.insert(raw).inserted { return raw }
        var candidate = "\(raw)#\(panelID)"
        var suffix = 2
        while !used.insert(candidate).inserted {
            candidate = "\(raw)#\(panelID)-\(suffix)"
            suffix += 1
        }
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
