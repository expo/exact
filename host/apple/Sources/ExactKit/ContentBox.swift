// Every box with padding or a border is sent its CSS content box and the
// padding layout resolved (`fieldContent`; a percentage is of the
// containing block, CSS Box Model 3 §4.1). That applied geometry is the one
// source for what is placed in the box, for its insets and for pointer
// offsets: it is held with the frame beneath a sheet and through a failed
// layout, where a style row is not. A box sent none has no inset.
import CoreGraphics
#if os(iOS) || os(tvOS)
import UIKit
#else
import AppKit
#endif

package struct FlightImagePlacement {
    package var image: CGRect
    package var clip: CGRect
    /// Whether the fitted image covers the laid-out border box with no letterbox or content margin.
    package var coversBox: Bool

    package init(image: CGRect, clip: CGRect, coversBox: Bool) {
        self.image = image; self.clip = clip; self.coversBox = coversBox
    }

    package static func rectCovers(image: CGRect, clip: CGRect, box: CGRect, tol: CGFloat = 0.5) -> Bool {
        box.width > 0 && box.height > 0
            && image.minX <= box.minX + tol && image.minY <= box.minY + tol
            && image.maxX >= box.maxX - tol && image.maxY >= box.maxY - tol
            && clip.minX <= box.minX + tol && clip.minY <= box.minY + tol
            && clip.maxX >= box.maxX - tol && clip.maxY >= box.maxY - tol
    }

    package func fraction(in box: CGRect, coversBox: Bool) -> Self {
        guard box.width > 0, box.height > 0 else { return Self(image: .zero, clip: .zero, coversBox: coversBox) }
        return Self(image: RasterGeometry.unitRect(image, in: box), clip: RasterGeometry.unitRect(clip, in: box), coversBox: coversBox)
    }
}

private final class FlightCornerMaskLayer: CAShapeLayer {}

extension NodeView {
    /// Native fields keep their published editor box for field layout (LLP
    /// 1104 D5) and read their padding rows. Other content uses the published
    /// box, or the bounds of a box sent none.
    /// The bounds at the size layout gave: a box drawn on the pixel grid
    /// can be up to a device pixel smaller or larger (`PixelGridIOS.swift`,
    /// `PixelGridMac.swift`), and its text wraps at layout's width, not the
    /// drawn one.
    package var layoutBounds: CGRect { CGRect(origin: laidOutBox.origin, size: grid?.layout.size ?? bounds.size) }
    /// The frame layout sent, where the drawn one is on the pixel grid.
    package var laidOutFrame: CGRect { grid?.layout ?? frame }

    package func contentBox() -> CGRect {
        contentBox(in: layoutBounds)
    }

    /// The CSS content box in laid-out border-box coordinates (origin `(0, 0)`), independent of any
    /// iOS `laidOutOrigin` reach/cover shift. Used by scroll-content coordinate spaces (`CollectionIOS`).
    package func laidOutContentBox() -> CGRect {
        contentBox(in: CGRect(origin: .zero, size: grid?.layout.size ?? bounds.size))
    }

    /// The content box as drawn: each edge on the device pixel its absolute
    /// position rounds to, as the box's own edges are (Chromium paints an
    /// image into its content box snapped so). A picture placed at layout's
    /// size leaves the last device pixel bare wherever the grid draws the box
    /// a pixel larger: a hairline of the page between two photos that meet.
    package func drawnContentBox() -> CGRect {
        let content = contentBox()
        guard let place = grid else { return content }
        let o = laidOutBox.origin
        return PixelGrid.place(content.offsetBy(dx: -o.x, dy: -o.y), in: place.origin, scale: CGFloat(place.origin.scale)).drawn.offsetBy(dx: o.x, dy: o.y)
    }

    private func contentBox(in layout: CGRect) -> CGRect {
        if !isNativeTextControl {
            return kernelContentBox?.offsetBy(dx: layout.minX, dy: layout.minY) ?? layout
        }
        let uniform = number("border_width")
        return layout.insetBy(
            left: number("border_width_left", uniform) + number("padding_left"),
            top: number("border_width_top", uniform) + number("padding_top"),
            right: number("border_width_right", uniform) + number("padding_right"),
            bottom: number("border_width_bottom", uniform) + number("padding_bottom"))
    }

    package func flightImagePlacement(natural: CGSize, in box: CGRect) -> FlightImagePlacement {
        let fit = style["object_fit"]?.string ?? "fill"
        let layout = CGRect(origin: box.origin, size: grid?.layout.size ?? box.size)
        let content = contentBox(in: layout)
        let image: CGRect
        let covers: Bool
        if layout.width > 0, layout.height > 0 {
            image = natural.width > 0 && natural.height > 0
                ? RasterGeometry.rect(natural: natural, content: content, fit: fit, position: style["object_position"]?.array)
                : box
            // Evaluate coverage in unsnapped layout coordinates so pixel-grid rounding never misclassifies a cover card.
            covers = FlightImagePlacement.rectCovers(image: image, clip: content, box: layout)
        } else {
            // Deferred zero-size layout (`hold_presented` Form 2): infer coverage from `object_fit` and content inset.
            image = box
            covers = (fit == "cover" || fit == "fill") && kernelContentBox == nil
        }
        return FlightImagePlacement(image: image, clip: content, coversBox: covers).fraction(in: box, coversBox: covers)
    }

    package static let allFlightCorners: CACornerMask = [
        .layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMaxXMaxYCorner, .layerMinXMaxYCorner,
    ]

    /// Visible solid `background_color` fill (non-zero alpha), or `nil` when absent/transparent.
    package var visibleBackgroundFill: CGColor? {
        cgColor("background_color").flatMap { $0.alpha > 0 ? $0 : nil }
    }

    /// Resolved per-corner radii `[tl, tr, br, bl]` in `box`.
    package func flightCornerRadii(in box: CGRect) -> FlightCornerRadii {
        FlightCornerRadii(cornerRadii(in: box))
    }

    /// Resting photo-edge appearance: corners and solid fill move onto `imageLayer` only when the
    /// fitted photo covers the full box (a letterboxed `contain` image keeps square photo edges).
    package func flightPhotoEdge(placement: FlightImagePlacement, in box: CGRect) -> FlightPhotoEdge {
        placement.coversBox
            ? FlightPhotoEdge(radii: flightCornerRadii(in: box), fill: visibleBackgroundFill)
            : .none
    }

    /// Whether an active image flight owns this view's outer corner mask (so `applyBoxMask` leaves it intact).
    package var flightOwnsBoxMask: Bool {
        flightLook != nil && flightLook?.scale == nil && kind == "image"
            && style["clip_path"] == nil && style["mask_image"] == nil && !hasBoxFilter
    }

    /// Apply interpolated per-corner radii to `target`, using `CALayer.cornerRadius` + `maskedCorners`
    /// when a single circular/continuous radius represents all positive corners and a `CAShapeLayer` mask
    /// otherwise so mixed or partial-to-partial corners interpolate smoothly without snapping.
    package func applyFlightCorners(_ radii: FlightCornerRadii, to target: CALayer,
                                    clipWhenZero: Bool = false, replaceShapeMask: Bool = false) {
        let local = CGRect(origin: .zero, size: target.bounds.size)
        let shape = CornerShape(style["corner_shape"])
        let canReplaceMask = replaceShapeMask || target.mask == nil || target.mask is FlightCornerMaskLayer
        if radii.isZero {
            if canReplaceMask, target.mask != nil { target.mask = nil }
            target.cornerRadius = 0
            target.maskedCorners = Self.allFlightCorners
            target.masksToBounds = clipWhenZero
            return
        }
        let maxHalf = min(local.width, local.height) / 2 + 0.01
        if let uniform = radii.uniformRadius, uniform > 0, uniform <= maxHalf,
           shape == nil || shape?.isAppleContinuous == true {
            if canReplaceMask, target.mask != nil { target.mask = nil }
            target.cornerRadius = uniform
            target.cornerCurve = shape?.isAppleContinuous == true ? .continuous : .circular
            target.maskedCorners = radii.cornerMask
            target.masksToBounds = true
            return
        }
        if canReplaceMask, local.width > 0, local.height > 0 {
            let reduced = BorderPaint.reduced(radii.sizes, in: local)
            let mask = (target.mask as? FlightCornerMaskLayer) ?? FlightCornerMaskLayer()
            mask.frame = local
            mask.path = BorderPaint.roundedRect(local, reduced, shape: shape)
            mask.fillColor = CGColor(gray: 1, alpha: 1)
            if target.mask !== mask { target.mask = mask }
            target.cornerRadius = 0
            target.maskedCorners = Self.allFlightCorners
            target.masksToBounds = true
        } else {
            target.cornerRadius = radii.maxRadius
            target.cornerCurve = shape?.isAppleContinuous == true ? .continuous : .circular
            let mask = radii.cornerMask
            target.maskedCorners = mask.isEmpty ? Self.allFlightCorners : mask
            target.masksToBounds = true
        }
    }

    package func clearFlightCornerMask(from target: CALayer?) {
        if target?.mask is FlightCornerMaskLayer { target?.mask = nil }
    }

    /// Restore a landed view's corner mask, fill suppression, box layer, gradient, and authored clip mask.
    package func restoreFlightBox() {
        #if os(iOS) || os(tvOS)
        let target: CALayer? = layer
        #else
        let target: CALayer? = layer
        #endif
        clearFlightCornerMask(from: target)
        target?.maskedCorners = Self.allFlightCorners
        syncBoxFillVisibility()
        applyBoxLayer()
        applyGradientLayer()
        applyBoxMask()
    }

    /// Where a flying image is drawn in its shown box at `progress`: moves in points from A's
    /// drawn rectangle to B's.
    package static func interpolateFlightRect(from: CGSize, fit start: CGRect, to: CGSize, fit end: CGRect, progress p: CGFloat) -> CGRect {
        func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + (b - a) * p }
        return CGRect(x: mix(start.minX * from.width, end.minX * to.width),
                      y: mix(start.minY * from.height, end.minY * to.height),
                      width: mix(start.width * from.width, end.width * to.width),
                      height: mix(start.height * from.height, end.height * to.height))
    }

    private static func blendFill(from: CGColor?, to: CGColor?, progress: CGFloat) -> CGColor? {
        guard from != nil || to != nil else { return nil }
        let p = max(0, min(1, progress))
        if let from, to == nil {
            if p >= 1 { return nil }
            return p <= 0 ? from : from.copy(alpha: from.alpha * (1 - p))
        }
        if let to, from == nil {
            if p <= 0 { return nil }
            return p >= 1 ? to : to.copy(alpha: to.alpha * p)
        }
        guard let from, let to else { return nil }
        if p <= 0 { return from }
        if p >= 1 { return to }
        guard let srgb = CGColorSpace(name: CGColorSpace.sRGB),
              let a = from.converted(to: srgb, intent: .defaultIntent, options: nil)?.components, a.count == 4,
              let b = to.converted(to: srgb, intent: .defaultIntent, options: nil)?.components, b.count == 4 else {
            return p < 0.5 ? from : to
        }
        return CGColor(colorSpace: srgb, components: [
            a[0] + (b[0] - a[0]) * p, a[1] + (b[1] - a[1]) * p,
            a[2] + (b[2] - a[2]) * p, a[3] + (b[3] - a[3]) * p,
        ])
    }

    /// Whether this image visibly paints a box matte (background fill, animated background, gradient,
    /// or border) outside its fitted pixels — e.g. an intentional frame around a `contain` image.
    package func hasImageBoxMatte(placement: FlightImagePlacement) -> Bool {
        let uniform = number("border_width")
        let sides = ["top", "right", "bottom", "left"]
        let hasBorder = sides.contains { side in
            let styleName = style["border_style_" + side]?.string
            return number("border_width_" + side, uniform) > 0 && styleName != "none" && styleName != "hidden"
        }
        if hasBorder { return true }
        let hasFill = visibleBackgroundFill != nil
        let hasAnimatedFill = presenter?.boxAnimations.hasBackgroundColorAnimation(id) == true
        let hasGradient = style["background_image"] != nil
        return (hasFill || hasAnimatedFill || hasGradient) && !placement.coversBox
    }

    /// Whether `applyImageLayer` will render a bitmap sublayer for this flying node.
    package func canFlyOnImageLayer(stand: (any ImageLease)?) -> Bool {
        #if os(iOS) || os(tvOS)
        let symbol = hasSymbol
        #else
        let symbol = hasSymbolLeaf
        #endif
        return kind == "image" && !cssVisibilityHidden && !symbol
            && style["image_rendering"]?.string != "pixelated"
            && style["tint_color"] == nil
            && (raster?.image ?? stand?.image) != nil
    }

    /// Compute the complete `FlightLook` for one frame of an image flight on iOS or macOS.
    package func flightImageLook(start: FlightImagePlacement?, natural: CGSize, stand: (any ImageLease)?,
                                 fromSize: CGSize, toSize: CGSize, shownSize: CGSize, slotBounds: CGRect,
                                 fromBoxRadii: FlightCornerRadii, fromEdge: FlightPhotoEdge,
                                 fromHidingBoxFill: Bool, progress p: CGFloat) -> FlightLook {
        let toBox = CGRect(origin: .zero, size: toSize)
        let end = flightImagePlacement(natural: natural, in: slotBounds)
        let startP = start ?? end
        let imgRect = Self.interpolateFlightRect(from: fromSize, fit: startP.image, to: toSize, fit: end.image, progress: p)
        let clipRect = Self.interpolateFlightRect(from: fromSize, fit: startP.clip, to: toSize, fit: end.clip, progress: p)
        let coversNow = (p <= 0 && startP.coversBox) || (p >= 1 && end.coversBox)
            || (startP.coversBox && end.coversBox)
            || FlightImagePlacement.rectCovers(image: imgRect, clip: clipRect, box: CGRect(origin: .zero, size: shownSize))
        let boxRadii = FlightCornerRadii.mix(fromBoxRadii, flightCornerRadii(in: toBox), progress: p)
        let canFly = canFlyOnImageLayer(stand: stand)
        let matte = hasImageBoxMatte(placement: end)
        let toEdge = flightPhotoEdge(placement: end, in: toBox)
        let hideFill = canFly && !matte
            && (!startP.coversBox || !end.coversBox || (fromHidingBoxFill && style["background_image"] == nil))
        let photoRadii = canFly ? FlightCornerRadii.mix(fromEdge.radii, toEdge.radii, progress: p) : .zero
        let photoFill = hideFill ? Self.blendFill(from: fromEdge.fill, to: toEdge.fill, progress: p) : nil
        return FlightLook(image: imgRect, contentClip: clipRect, stand: stand, boxRadii: boxRadii,
                          imageEdge: FlightPhotoEdge(radii: photoRadii, fill: photoFill),
                          coversBox: coversNow, hideBoxFill: hideFill)
    }

    /// A content-box update can move content without changing the node's frame.
    func applyKernelContentBox(_ box: CGRect?, padding: [CGFloat?]?) {
        let moved = kernelContentBox != box
        kernelContentBox = box; kernelPadding = padding
        if moved, usesContentTransformBox { applyTransform() }
        // Flow exclusion shapes are translated by `-contentBox().origin`, so a
        // same-width origin shift invalidates the cached flow layout.
        if moved, !flowShapes.isEmpty { cachedTextLayout = nil }
        layoutField(); layoutTextArea(); video?.layout(); layoutContent()
        #if os(iOS) || os(tvOS)
        setNeedsLayout(); setNeedsDisplay()
        #else
        layerPaintCache = nil
        needsLayout = true; needsDisplay = true
        if moved, hasInlineLinkCursorRects { presenter?.noteCursorRects(self) }
        #endif
    }

    /// Clips `ctx` to the content edge's curve, where CSS trims a replaced
    /// element's content (CSS Backgrounds 3 §5.3, "Corner Clipping"): each
    /// radius less the border and padding beside it, so a bordered rounded
    /// image sits inside its border's inner curve.
    func clipToContentEdge(_ ctx: CGContext, _ content: CGRect) {
        let radii = BorderPaint.contentRadii(cornerSizes(in: layoutBounds), outer: layoutBounds, inner: content)
        ctx.addPath(BorderPaint.roundedRect(content, radii, shape: CornerShape(style["corner_shape"])))
        ctx.clip()
    }

    /// Places what draws in the content box at it, as a video is
    /// (`VideoModule.layout`): an `svg`'s scene, or a 2D canvas's bitmap,
    /// clipped to the content edge's curve as the web clips replaced content
    /// (CSS Backgrounds 3 §4.2, §4.3). Laid out with the view, it waits with
    /// its frame and content box wherever those wait.
    func layoutContent() {
        if props["listMarker"] != nil { layoutProseMarker() }
        guard kind == "svg" || kind == "canvas2d", let presenter else { return }
        let box = contentBox()
        if kind == "svg" {
            #if os(macOS)
            let hadCursor = hasSvgShapeCursor
            presenter.svg?.place(id, in: box)
            let hasCursor = hasSvgShapeCursor
            if hasCursor != hadCursor { presenter.noteCursorRects(self) }
            if tracking != nil || hasCursor { syncHoverTracking() }
            #else
            presenter.svg?.place(id, in: box)
            #endif
            return
        }
        let outer = laidOutBox
        let radii = BorderPaint.contentRadii(cornerSizes(in: outer), outer: outer, inner: box)
        presenter.canvas2d.place(id, in: box, radii: radii) { [weak self] natural in
            guard let self else { return box }
            return IconPath.placed(natural: natural, fit: self.style["object_fit"]?.string ?? "fill",
                                   position: self.style["object_position"]?.array, in: box)
        }
    }

    /// The padding on `side` ("top", "right", "bottom" or "left") in points,
    /// as layout resolved and sent it.
    package func padding(_ side: String) -> CGFloat {
        if isNativeTextControl { return number("padding_" + side) }
        return writtenPadding(side) ?? 0
    }

    /// The padding on `side` as layout sent it, `nil` where none was sent or
    /// a native button's author left the side unsaid.
    func writtenPadding(_ side: String) -> CGFloat? {
        guard let p = kernelPadding else { return nil }
        switch side {
        case "top": return p[0]
        case "right": return p[1]
        case "bottom": return p[2]
        default: return p[3]
        }
    }
}
