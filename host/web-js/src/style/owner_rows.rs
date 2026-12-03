//! @ref LLP 1123 D17 — the safe-area forms the browser has no counterpart for, which the web writes
//! no CSS for, as the web host's `css.rs` skips them: D4's ignore, D8's declared margins, D9's
//! tracking, D11's reservations, D12's bars, D13's reach and extension, D14's scroll insets and edge
//! effects, and D16's aspect fit.

use exact_kernel::StyleId;

/// Whether `id` is one of LLP 1123's rows the browser has no counterpart for.
pub(crate) fn unwritten(id: StyleId) -> bool {
    matches!(
        id,
        StyleId::ScrollContentInsetTop
            | StyleId::ScrollContentInsetRight
            | StyleId::ScrollContentInsetBottom
            | StyleId::ScrollContentInsetLeft
            | StyleId::ScrollVerticalIndicatorInsetsTop
            | StyleId::ScrollVerticalIndicatorInsetsRight
            | StyleId::ScrollVerticalIndicatorInsetsBottom
            | StyleId::ScrollVerticalIndicatorInsetsLeft
            | StyleId::ScrollHorizontalIndicatorInsetsTop
            | StyleId::ScrollHorizontalIndicatorInsetsRight
            | StyleId::ScrollHorizontalIndicatorInsetsBottom
            | StyleId::ScrollHorizontalIndicatorInsetsLeft
            | StyleId::SafeAreaExtendBoundsTop
            | StyleId::SafeAreaExtendBoundsRight
            | StyleId::SafeAreaExtendBoundsBottom
            | StyleId::SafeAreaExtendBoundsLeft
            | StyleId::ScrollInsetAdjustment
            | StyleId::ScrollIndicatorAdjustment
            | StyleId::SafeAreaTrack
            | StyleId::SafeAreaAspectFit
            | StyleId::ScrollEdgeEffectSoft
            | StyleId::ScrollEdgeEffectHard
            | StyleId::ScrollEdgeEffectHidden
            | StyleId::SafeAreaReach
            | StyleId::SafeAreaReachEdges
            | StyleId::SafeAreaExtend
            | StyleId::SafeAreaIgnore
            | StyleId::SafeAreaIgnoreAlign
            | StyleId::SafeAreaBar
            | StyleId::LayoutMarginTop
            | StyleId::LayoutMarginRight
            | StyleId::LayoutMarginBottom
            | StyleId::LayoutMarginLeft
            | StyleId::LayoutMarginLeading
            | StyleId::LayoutMarginTrailing
            | StyleId::LayoutMarginsPreserved
            | StyleId::LayoutMarginsFromSafeArea
            | StyleId::LayoutMarginsMinimum
            | StyleId::AdditionalSafeAreaTop
            | StyleId::AdditionalSafeAreaRight
            | StyleId::AdditionalSafeAreaBottom
            | StyleId::AdditionalSafeAreaLeft
            | StyleId::SafeAreaPaddingTop
            | StyleId::SafeAreaPaddingRight
            | StyleId::SafeAreaPaddingBottom
            | StyleId::SafeAreaPaddingLeft
    )
}
