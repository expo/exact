import UIKit

@MainActor func cullRows(_ scroll: SceneScroll) { RowCull.attached(scroll)?.layout(scroll) }
@MainActor func cullAfterApply(_ host: SessionView) { RowCull.afterApply(host) }
@MainActor func pauseRowCull(_ view: UIView) -> (() -> Void)? { RowCull.pause(view) }
func hiddenForHit(_ view: UIView) -> Bool { view.layer.isHidden }
