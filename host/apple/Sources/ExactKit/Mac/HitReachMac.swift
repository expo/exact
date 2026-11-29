// A node's hit reach on AppKit: where, in its superview, it or any view inside it can take a hit, kept until the
// hit geometry next changes (a frame, a move, a transform, a batch's styles). A box with visible overflow asks
// every child whenever the point is outside it (`overflowHit`), in case a descendant overflows to it, so a hit test
// walked every view under a box the pointer was nowhere near: across a grid of rows of cards that was every card
// for each pointer move, and for each wheel event, which AppKit routes by a hit test (measured on an 18-column
// library grid: the largest share of the main thread while it scrolled). With the reach kept, `hitTest` passes such
// a subtree at once. A box whose hits cannot be bounded this simply (a canvas's placements, an overlay, glass, a
// surface, a box in 3D space, one clipped on one axis, a scroller reaching past its box) keeps the full walk.
#if os(macOS)
import AppKit

extension NodeView {
    /// Bumped by every change that can move where a node takes a hit; a reach kept from an earlier epoch is stale.
    nonisolated(unsafe) static var hitEpoch: UInt64 = 0
    static func hitGeometryChanged() { hitEpoch &+= 1 }

    /// Where this node or a view inside it can take a hit, in its superview's coordinates (`.null`: nowhere, a
    /// hidden box); nil where that is not bounded, which keeps `hitTest`'s full walk.
    var hitReach: CGRect? {
        if let kept = keptHitReach, kept.epoch == NodeView.hitEpoch { return kept.reach }
        let reach = measureHitReach()
        keptHitReach = (NodeView.hitEpoch, reach)
        return reach
    }

    private func measureHitReach() -> CGRect? {
        if isHidden { return .null }
        guard let sup = superview, overlay == nil, placement == nil, !placementHidden, surface == nil, glassGeometry == nil,
              !isProjectedSectionWrapper, !clipsOneAxis, !standsInSpace else { return nil }
        // A scroller's scroll view can reach past its box (`scrollReachHit`).
        if scroll != nil, !NSEdgeInsetsEqual(reach, NSEdgeInsetsZero) { return nil }
        var local = hitBounds
        // What clips its children keeps their hits inside it: AppKit's walk stops at the frame, and `overflowHit`
        // asks no child of a scroller, a clipped box or one clipping both axes.
        let overflows = [style["overflow_x"], style["overflow_y"]].contains { ($0?.string ?? "visible") == "visible" }
        if scroll == nil, clipBox == nil, !clipsToBounds, overflows {
            for child in subviews {
                guard let reach = NodeView.hitReach(of: child) else { return nil }
                if !reach.isNull { local = local.union(reach) }
            }
        }
        // Into the superview: through the box's own transform where it has one (a turn, a scale, a press), as
        // `spaceHit` carries a point back through it.
        if let h = plane {
            let corners = [CGPoint(x: local.minX, y: local.minY), CGPoint(x: local.maxX, y: local.minY),
                           CGPoint(x: local.maxX, y: local.maxY), CGPoint(x: local.minX, y: local.maxY)].map { NodeView.map(h, $0) }
            guard corners.allSatisfy({ $0.x.isFinite && $0.y.isFinite }) else { return nil }
            let xs = corners.map(\.x), ys = corners.map(\.y)
            return CGRect(x: xs.min()!, y: ys.min()!, width: xs.max()! - xs.min()!, height: ys.max()! - ys.min()!)
        }
        return convert(local, to: sup)
    }

    /// `view`'s hit reach in its superview's coordinates: a node's kept one; a native view's frame, with the
    /// reaches of the views inside it, since a node under it is asked past its frame by an ancestor's overflow walk.
    static func hitReach(of view: NSView) -> CGRect? {
        if let node = view as? NodeView { return node.hitReach }
        if view.isHidden { return .null }
        guard view.layer.map({ CATransform3DIsIdentity($0.transform) }) ?? true else { return nil }
        var reach = view.frame
        for child in view.subviews {
            guard let inner = hitReach(of: child) else { return nil }
            if !inner.isNull { reach = reach.union(view.convert(inner, to: view.superview)) }
        }
        return reach
    }
}
#endif
