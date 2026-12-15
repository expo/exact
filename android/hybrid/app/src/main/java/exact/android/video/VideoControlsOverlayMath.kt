package exact.android

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

internal data class VideoOverlayCutout(
    val leftPx: Float,
    val topPx: Float,
    val rightPx: Float,
    val bottomPx: Float,
    val rTLPx: Float = 0f,
    val rTRPx: Float = 0f,
    val rBRPx: Float = 0f,
    val rBLPx: Float = 0f,
    val quadPx: FloatArray? = null,
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is VideoOverlayCutout) return false
        if (abs(leftPx - other.leftPx) > 0.25f ||
            abs(topPx - other.topPx) > 0.25f ||
            abs(rightPx - other.rightPx) > 0.25f ||
            abs(bottomPx - other.bottomPx) > 0.25f ||
            abs(rTLPx - other.rTLPx) > 0.25f ||
            abs(rTRPx - other.rTRPx) > 0.25f ||
            abs(rBRPx - other.rBRPx) > 0.25f ||
            abs(rBLPx - other.rBLPx) > 0.25f
        ) {
            return false
        }
        val a = quadPx
        val b = other.quadPx
        if (a == null && b == null) return true
        if (a == null || b == null || a.size != b.size) return false
        for (i in a.indices) {
            if (abs(a[i] - b[i]) > 0.25f) return false
        }
        return true
    }

    override fun hashCode(): Int {
        var h = leftPx.roundToInt()
        h = 31 * h + topPx.roundToInt()
        h = 31 * h + rightPx.roundToInt()
        h = 31 * h + bottomPx.roundToInt()
        h = 31 * h + rTLPx.roundToInt()
        h = 31 * h + (quadPx?.size ?: 0)
        return h
    }
}

private fun isSplitColumnPeer(scene: SceneState, childId: Int, siblingId: Int): Boolean {
    val myEntry = scene.entryByNode[childId] ?: return false
    val sibEntry = scene.entryByNode[siblingId] ?: return false
    return myEntry.modalGroup == 0 && sibEntry.modalGroup == 0 &&
        myEntry.outlet != 0 && myEntry.outlet == sibEntry.outlet &&
        myEntry.column != sibEntry.column
}

private fun isVisuallyPaintedOverlay(node: SceneNode): Boolean {
    if ((node.bgColor ushr 24) > 0) return true
    if ((node.borderTop > 0f && (node.borderColorTop ushr 24) > 0) ||
        (node.borderRight > 0f && (node.borderColorRight ushr 24) > 0) ||
        (node.borderBottom > 0f && (node.borderColorBottom ushr 24) > 0) ||
        (node.borderLeft > 0f && (node.borderColorLeft ushr 24) > 0)
    ) {
        return true
    }
    return when (node.kind) {
        KIND_TEXT -> node.text.isNotEmpty() || node.children.isNotEmpty()
        KIND_BUTTON -> node.text.isNotEmpty() || node.label.isNotEmpty()
        KIND_IMAGE -> node.imageUrl.isNotEmpty()
        KIND_SVG, KIND_FIELD, KIND_NATIVE_VIEW, KIND_VIDEO -> true
        else -> false
    }
}

private fun buildAncestorChain(scene: SceneState, videoId: Int, chain: IntArray): Int {
    var depth = 0
    var at = videoId
    while (at != 0 && depth < MAX_SCENE_DEPTH) {
        chain[depth++] = at
        at = scene.nodes[at]?.parentId ?: return 0
    }
    if (depth == 0) return 0
    val topId = chain[depth - 1]
    for (r in scene.roots) {
        if (r == topId) return depth
    }
    return 0
}

private fun applyNodeMatrixAndClip(
    scene: SceneState,
    node: SceneNode,
    gt: GestureController.TransformState?,
    mat: VideoAffine2D,
    clip: FloatArray,
    scratchBounds: FloatArray,
    includeScrollTranslate: Boolean,
): Boolean {
    val effH = gt.heightOr(node.shownHeight)
    val col = scene.columnOf(node.id)
    mat.preTranslate(
        node.shownX + scene.transforms.dx(node) + (col?.colX ?: 0f) + (gt?.tx ?: 0f),
        node.shownY + scene.transforms.dy(node) + (gt?.ty ?: 0f),
    )
    if (gt != null && gt.hasNonIdentity()) {
        if (gt.scale <= 0f) return false
        if (gt.rotateDeg != 0f) {
            mat.preRotate(gt.rotateDeg, node.shownWidth * 0.5f, effH * 0.5f)
        }
        if (gt.scale != 1f) {
            mat.preScale(gt.scale, gt.scale, node.shownWidth * 0.5f, effH * 0.5f)
        }
    }
    if (col != null && col.colW > 0f) {
        mat.mapRectBounds(0f, 0f, col.colW, max(effH, 1e6f), scratchBounds)
        clip[0] = max(clip[0], scratchBounds[0])
        clip[2] = min(clip[2], scratchBounds[2])
    }
    if (node.isScrollable) {
        if (node.shownWidth <= 0f || effH <= 0f) return false
        mat.mapRectBounds(0f, 0f, node.shownWidth, effH, scratchBounds)
        clip[0] = max(clip[0], scratchBounds[0])
        clip[1] = max(clip[1], scratchBounds[1])
        clip[2] = min(clip[2], scratchBounds[2])
        clip[3] = min(clip[3], scratchBounds[3])
        if (includeScrollTranslate && (node.scrollX != 0f || node.scrollY != 0f)) {
            mat.preTranslate(-node.scrollX, -node.scrollY)
        }
    } else if (node.clipEnabled) {
        if (node.clipW <= 0f || node.clipH <= 0f) return false
        mat.mapRectBounds(node.clipX, node.clipY, node.clipX + node.clipW, node.clipY + node.clipH, scratchBounds)
        clip[0] = max(clip[0], scratchBounds[0])
        clip[1] = max(clip[1], scratchBounds[1])
        clip[2] = min(clip[2], scratchBounds[2])
        clip[3] = min(clip[3], scratchBounds[3])
    }
    return clip[2] > clip[0] && clip[3] > clip[1]
}

/**
 * Returns `true` when an authored node painted after `videoId` claims touch at `(xDp, yDp)`
 * in root canvas dp, so `ControlsOverlayView` yields the tap to `ExactCanvasView`.
 */
internal fun isPointCoveredByLaterVideoOverlay(
    scene: SceneState,
    videoId: Int,
    xDp: Float,
    yDp: Float,
    hiddenReorderRowId: Int = 0,
    transformFor: (Int) -> GestureController.TransformState? = { null },
): Boolean {
    val chain = IntArray(MAX_SCENE_DEPTH)
    val depth = buildAncestorChain(scene, videoId, chain)
    if (depth == 0) return false
    val hasActiveModal = scene.hasActiveModalEntry()
    val parentMat = VideoAffine2D()
    val parentInv = VideoAffine2D()
    val clip = floatArrayOf(
        Float.NEGATIVE_INFINITY,
        Float.NEGATIVE_INFINITY,
        Float.POSITIVE_INFINITY,
        Float.POSITIVE_INFINITY,
    )
    val scratchBounds = FloatArray(4)
    val topIdx = depth - 1
    for (i in topIdx downTo 0) {
        if (xDp < clip[0] || xDp > clip[2] || yDp < clip[1] || yDp > clip[3]) return false
        val childId = chain[i]
        val siblings = if (i == topIdx) scene.roots else (scene.nodes[chain[i + 1]]?.children ?: return false)
        var childIdx = -1
        for (k in siblings.indices) {
            if (siblings[k] == childId) {
                childIdx = k
                break
            }
        }
        if (childIdx >= 0 && childIdx + 1 < siblings.size && parentMat.invertTo(parentInv)) {
            val localX = parentInv.mapX(xDp, yDp)
            val localY = parentInv.mapY(xDp, yDp)
            for (k in siblings.size - 1 downTo childIdx + 1) {
                val sibId = siblings[k]
                if (isSplitColumnPeer(scene, childId, sibId)) continue
                val sib = scene.nodes[sibId] ?: continue
                if (hitTestOverlaySubtree(
                        scene = scene,
                        node = sib,
                        localX = localX,
                        localY = localY,
                        hasActiveModal = hasActiveModal,
                        hiddenReorderRowId = hiddenReorderRowId,
                        transformFor = transformFor,
                        depth = 0,
                    )
                ) {
                    return true
                }
            }
        }
        val cur = scene.nodes[childId] ?: return false
        if (cur.isCovered || cur.isDialogRoot || cur.opacity <= 0f ||
            (hiddenReorderRowId != 0 && cur.id == hiddenReorderRowId)
        ) {
            return false
        }
        val gt = transformFor(childId)
        if (gt != null && gt.opacity <= 0f) return false
        if (!applyNodeMatrixAndClip(scene, cur, gt, parentMat, clip, scratchBounds, includeScrollTranslate = true)) {
            return false
        }
    }
    val videoNode = scene.nodes[videoId] ?: return false
    if (videoNode.children.isNotEmpty() && parentMat.invertTo(parentInv)) {
        val localX = parentInv.mapX(xDp, yDp)
        val localY = parentInv.mapY(xDp, yDp)
        for (k in videoNode.children.size - 1 downTo 0) {
            val child = scene.nodes[videoNode.children[k]] ?: continue
            if (hitTestOverlaySubtree(
                    scene = scene,
                    node = child,
                    localX = localX,
                    localY = localY,
                    hasActiveModal = hasActiveModal,
                    hiddenReorderRowId = hiddenReorderRowId,
                    transformFor = transformFor,
                    depth = 0,
                )
            ) {
                return true
            }
        }
    }
    return false
}

private fun hitTestOverlaySubtree(
    scene: SceneState,
    node: SceneNode,
    localX: Float,
    localY: Float,
    hasActiveModal: Boolean,
    hiddenReorderRowId: Int,
    transformFor: (Int) -> GestureController.TransformState?,
    depth: Int,
): Boolean {
    if (depth >= MAX_SCENE_DEPTH) return false
    if (node.isCovered || node.isDialogRoot || node.opacity <= 0f ||
        (hiddenReorderRowId != 0 && node.id == hiddenReorderRowId)
    ) {
        return false
    }
    if (node.inert && !hasActiveModal) return false
    val gt = transformFor(node.id)
    if (gt != null && (gt.opacity <= 0f || gt.scale <= 0f)) return false
    val effH = gt.heightOr(node.shownHeight)
    val column = scene.columnOf(node.id)
    val colX = column?.colX ?: 0f
    val dxNode = node.shownX + scene.transforms.dx(node)
    val dyNode = node.shownY + scene.transforms.dy(node)
    val nx: Float
    val ny: Float
    if (gt != null && gt.hasNonIdentity()) {
        val cx = node.shownWidth * 0.5f
        val cy = effH * 0.5f
        val dx = localX - (dxNode + colX + gt.tx + cx)
        val dy = localY - (dyNode + gt.ty + cy)
        val rad = -gt.rotateDeg * (Math.PI / 180.0)
        val c = cos(rad).toFloat()
        val s = sin(rad).toFloat()
        nx = (dx * c - dy * s) / gt.scale + cx
        ny = (dx * s + dy * c) / gt.scale + cy
    } else {
        nx = localX - dxNode - colX
        ny = localY - dyNode
    }
    val inside = node.shownWidth > 0f && effH > 0f && nx >= 0f && ny >= 0f && nx <= node.shownWidth && ny <= effH
    if (column != null && (nx > column.colW || nx < 0f || ny < 0f)) return false
    val clipped = node.kind == KIND_SVG ||
        (node.isScrollable && !inside) ||
        (!node.isScrollable && node.clipEnabled &&
            (nx < node.clipX || ny < node.clipY || nx > node.clipX + node.clipW || ny > node.clipY + node.clipH))
    if (!clipped && node.children.isNotEmpty()) {
        val childX = if (node.isScrollable) nx + node.scrollX else nx
        val childY = if (node.isScrollable) ny + node.scrollY else ny
        for (i in node.children.size - 1 downTo 0) {
            val child = scene.nodes[node.children[i]] ?: continue
            if (hitTestOverlaySubtree(
                    scene = scene,
                    node = child,
                    localX = childX,
                    localY = childY,
                    hasActiveModal = hasActiveModal,
                    hiddenReorderRowId = hiddenReorderRowId,
                    transformFor = transformFor,
                    depth = depth + 1,
                )
            ) {
                return true
            }
        }
    }
    if (node.inert || !inside || node.isPointerNone) return false
    val hitOpaque = (node.isPressable && !node.isDisabled) ||
        node.hasGesture ||
        node.isReorderHandle ||
        node.isScrollable ||
        (node.motion?.touch ?: 0) != 0 ||
        (node.bgColor ushr 24) > 0 ||
        node.kind == KIND_NATIVE_VIEW ||
        node.kind == KIND_FIELD ||
        node.kind == KIND_VIDEO
    if (!hitOpaque) return false
    return pointInsideRoundedNativeNode(node, nx, ny, effH)
}

/**
 * Collects local-pixel cutout rects for visible authored nodes painted after `videoId`
 * that intersect the video's visible root bounds, so `ControlsOverlayView.dispatchDraw`
 * clips around them instead of drawing the scrim or playback bar over authored overlays.
 */
internal fun collectLaterVideoOverlayCutouts(
    scene: SceneState,
    videoId: Int,
    visLeftDp: Float,
    visTopDp: Float,
    visRightDp: Float,
    visBottomDp: Float,
    density: Float,
    hiddenReorderRowId: Int = 0,
    transformFor: (Int) -> GestureController.TransformState? = { null },
    out: MutableList<VideoOverlayCutout>,
) {
    if (visRightDp <= visLeftDp || visBottomDp <= visTopDp || density <= 0f) return
    val chain = IntArray(MAX_SCENE_DEPTH)
    val depth = buildAncestorChain(scene, videoId, chain)
    if (depth == 0) return
    val topIdx = depth - 1

    val videoMat = VideoAffine2D()
    val dummyClip = floatArrayOf(
        Float.NEGATIVE_INFINITY,
        Float.NEGATIVE_INFINITY,
        Float.POSITIVE_INFINITY,
        Float.POSITIVE_INFINITY,
    )
    val scratchBounds = FloatArray(4)
    for (i in topIdx downTo 0) {
        val cur = scene.nodes[chain[i]] ?: return
        val gt = transformFor(chain[i])
        if (!applyNodeMatrixAndClip(
                scene = scene,
                node = cur,
                gt = gt,
                mat = videoMat,
                clip = dummyClip,
                scratchBounds = scratchBounds,
                includeScrollTranslate = i > 0,
            )
        ) {
            return
        }
    }
    val invVideo = VideoAffine2D()
    if (!videoMat.invertTo(invVideo)) return

    val parentMat = VideoAffine2D()
    val clip = floatArrayOf(
        Float.NEGATIVE_INFINITY,
        Float.NEGATIVE_INFINITY,
        Float.POSITIVE_INFINITY,
        Float.POSITIVE_INFINITY,
    )
    for (i in topIdx downTo 0) {
        if (clip[2] <= visLeftDp || clip[0] >= visRightDp || clip[3] <= visTopDp || clip[1] >= visBottomDp) {
            return
        }
        val childId = chain[i]
        val siblings = if (i == topIdx) scene.roots else (scene.nodes[chain[i + 1]]?.children ?: return)
        var seen = false
        for (sibId in siblings) {
            if (sibId == childId) {
                seen = true
                continue
            }
            if (!seen || isSplitColumnPeer(scene, childId, sibId)) continue
            val sib = scene.nodes[sibId] ?: continue
            collectOverlayCutoutSubtree(
                scene = scene,
                node = sib,
                parentMat = parentMat,
                clipL = clip[0],
                clipT = clip[1],
                clipR = clip[2],
                clipB = clip[3],
                visLeftDp = visLeftDp,
                visTopDp = visTopDp,
                visRightDp = visRightDp,
                visBottomDp = visBottomDp,
                invVideo = invVideo,
                density = density,
                hiddenReorderRowId = hiddenReorderRowId,
                transformFor = transformFor,
                depth = 0,
                out = out,
            )
        }
        val cur = scene.nodes[childId] ?: return
        val gt = transformFor(childId)
        if (!applyNodeMatrixAndClip(scene, cur, gt, parentMat, clip, scratchBounds, includeScrollTranslate = true)) {
            return
        }
    }
    val videoNode = scene.nodes[videoId] ?: return
    for (cid in videoNode.children) {
        val child = scene.nodes[cid] ?: continue
        collectOverlayCutoutSubtree(
            scene = scene,
            node = child,
            parentMat = parentMat,
            clipL = clip[0],
            clipT = clip[1],
            clipR = clip[2],
            clipB = clip[3],
            visLeftDp = visLeftDp,
            visTopDp = visTopDp,
            visRightDp = visRightDp,
            visBottomDp = visBottomDp,
            invVideo = invVideo,
            density = density,
            hiddenReorderRowId = hiddenReorderRowId,
            transformFor = transformFor,
            depth = 0,
            out = out,
        )
    }
}

private fun collectOverlayCutoutSubtree(
    scene: SceneState,
    node: SceneNode,
    parentMat: VideoAffine2D,
    clipL: Float,
    clipT: Float,
    clipR: Float,
    clipB: Float,
    visLeftDp: Float,
    visTopDp: Float,
    visRightDp: Float,
    visBottomDp: Float,
    invVideo: VideoAffine2D,
    density: Float,
    hiddenReorderRowId: Int,
    transformFor: (Int) -> GestureController.TransformState?,
    depth: Int,
    out: MutableList<VideoOverlayCutout>,
) {
    if (depth >= MAX_SCENE_DEPTH) return
    if (node.isCovered || node.isDialogRoot || node.opacity <= 0f ||
        (hiddenReorderRowId != 0 && node.id == hiddenReorderRowId)
    ) {
        return
    }
    val gt = transformFor(node.id)
    if (gt != null && (gt.opacity <= 0f || gt.scale <= 0f)) return
    val effH = gt.heightOr(node.shownHeight)
    val nodeMat = VideoAffine2D().apply { setFrom(parentMat) }
    val col = scene.columnOf(node.id)
    nodeMat.preTranslate(
        node.shownX + scene.transforms.dx(node) + (col?.colX ?: 0f) + (gt?.tx ?: 0f),
        node.shownY + scene.transforms.dy(node) + (gt?.ty ?: 0f),
    )
    if (gt != null && gt.hasNonIdentity()) {
        if (gt.rotateDeg != 0f) nodeMat.preRotate(gt.rotateDeg, node.shownWidth * 0.5f, effH * 0.5f)
        if (gt.scale != 1f) nodeMat.preScale(gt.scale, gt.scale, node.shownWidth * 0.5f, effH * 0.5f)
    }
    val bounds = FloatArray(4)
    var nextClipL = clipL
    var nextClipT = clipT
    var nextClipR = clipR
    var nextClipB = clipB
    if (col != null && col.colW > 0f) {
        nodeMat.mapRectBounds(0f, 0f, col.colW, max(effH, 1e6f), bounds)
        nextClipL = max(nextClipL, bounds[0])
        nextClipR = min(nextClipR, bounds[2])
    }
    val hasArea = node.shownWidth > 0f && effH > 0f
    if (hasArea && isVisuallyPaintedOverlay(node)) {
        nodeMat.mapRectBounds(0f, 0f, node.shownWidth, effH, bounds)
        val rl = max(bounds[0], nextClipL)
        val rt = max(bounds[1], nextClipT)
        val rr = min(bounds[2], nextClipR)
        val rb = min(bounds[3], nextClipB)
        val ol = max(rl, visLeftDp)
        val ot = max(rt, visTopDp)
        val orr = min(rr, visRightDp)
        val ob = min(rb, visBottomDp)
        if (orr > ol && ob > ot) {
            if (nodeMat.isAxisAligned() && invVideo.isAxisAligned()) {
                val lx0 = invVideo.mapX(rl, rt) * density
                val ly0 = invVideo.mapY(rl, rt) * density
                val lx1 = invVideo.mapX(rr, rb) * density
                val ly1 = invVideo.mapY(rr, rb) * density
                val leftPx = min(lx0, lx1)
                val topPx = min(ly0, ly1)
                val rightPx = max(lx0, lx1)
                val bottomPx = max(ly0, ly1)
                val scalePx = abs(nodeMat.a * invVideo.a) * density
                val maxR = min(rightPx - leftPx, bottomPx - topPx) * 0.5f
                val clipLeftEdge = rl > bounds[0] + 0.01f
                val clipTopEdge = rt > bounds[1] + 0.01f
                val clipRightEdge = rr < bounds[2] - 0.01f
                val clipBottomEdge = rb < bounds[3] - 0.01f
                val rTL = if (clipLeftEdge || clipTopEdge) 0f else (node.radiusTL * scalePx).coerceIn(0f, maxR)
                val rTR = if (clipRightEdge || clipTopEdge) 0f else (node.radiusTR * scalePx).coerceIn(0f, maxR)
                val rBR = if (clipRightEdge || clipBottomEdge) 0f else (node.radiusBR * scalePx).coerceIn(0f, maxR)
                val rBL = if (clipLeftEdge || clipBottomEdge) 0f else (node.radiusBL * scalePx).coerceIn(0f, maxR)
                out.add(VideoOverlayCutout(leftPx, topPx, rightPx, bottomPx, rTL, rTR, rBR, rBL))
            } else {
                val rx0 = nodeMat.mapX(0f, 0f); val ry0 = nodeMat.mapY(0f, 0f)
                val rx1 = nodeMat.mapX(node.shownWidth, 0f); val ry1 = nodeMat.mapY(node.shownWidth, 0f)
                val rx2 = nodeMat.mapX(node.shownWidth, effH); val ry2 = nodeMat.mapY(node.shownWidth, effH)
                val rx3 = nodeMat.mapX(0f, effH); val ry3 = nodeMat.mapY(0f, effH)
                val qx0 = invVideo.mapX(rx0, ry0) * density; val qy0 = invVideo.mapY(rx0, ry0) * density
                val qx1 = invVideo.mapX(rx1, ry1) * density; val qy1 = invVideo.mapY(rx1, ry1) * density
                val qx2 = invVideo.mapX(rx2, ry2) * density; val qy2 = invVideo.mapY(rx2, ry2) * density
                val qx3 = invVideo.mapX(rx3, ry3) * density; val qy3 = invVideo.mapY(rx3, ry3) * density
                val minX = min(min(qx0, qx1), min(qx2, qx3))
                val minY = min(min(qy0, qy1), min(qy2, qy3))
                val maxX = max(max(qx0, qx1), max(qx2, qx3))
                val maxY = max(max(qy0, qy1), max(qy2, qy3))
                out.add(
                    VideoOverlayCutout(
                        leftPx = minX,
                        topPx = minY,
                        rightPx = maxX,
                        bottomPx = maxY,
                        quadPx = floatArrayOf(qx0, qy0, qx1, qy1, qx2, qy2, qx3, qy3),
                    ),
                )
            }
        }
    }
    if (node.kind == KIND_SVG || node.children.isEmpty()) return
    if (node.isScrollable) {
        if (!hasArea) return
        nodeMat.mapRectBounds(0f, 0f, node.shownWidth, effH, bounds)
        nextClipL = max(nextClipL, bounds[0])
        nextClipT = max(nextClipT, bounds[1])
        nextClipR = min(nextClipR, bounds[2])
        nextClipB = min(nextClipB, bounds[3])
        if (nextClipR <= visLeftDp || nextClipL >= visRightDp || nextClipB <= visTopDp || nextClipT >= visBottomDp) {
            return
        }
        if (node.scrollX != 0f || node.scrollY != 0f) {
            nodeMat.preTranslate(-node.scrollX, -node.scrollY)
        }
    } else if (node.clipEnabled) {
        if (node.clipW <= 0f || node.clipH <= 0f) return
        nodeMat.mapRectBounds(node.clipX, node.clipY, node.clipX + node.clipW, node.clipY + node.clipH, bounds)
        nextClipL = max(nextClipL, bounds[0])
        nextClipT = max(nextClipT, bounds[1])
        nextClipR = min(nextClipR, bounds[2])
        nextClipB = min(nextClipB, bounds[3])
        if (nextClipR <= visLeftDp || nextClipL >= visRightDp || nextClipB <= visTopDp || nextClipT >= visBottomDp) {
            return
        }
    }
    for (cid in node.children) {
        val child = scene.nodes[cid] ?: continue
        collectOverlayCutoutSubtree(
            scene = scene,
            node = child,
            parentMat = nodeMat,
            clipL = nextClipL,
            clipT = nextClipT,
            clipR = nextClipR,
            clipB = nextClipB,
            visLeftDp = visLeftDp,
            visTopDp = visTopDp,
            visRightDp = visRightDp,
            visBottomDp = visBottomDp,
            invVideo = invVideo,
            density = density,
            hiddenReorderRowId = hiddenReorderRowId,
            transformFor = transformFor,
            depth = depth + 1,
            out = out,
        )
    }
}
