package exact.android

internal const val TRACK_OVERFLOW = true

// Track overflow on geometry changes so painting and hit testing need no tree walk on scroll.
internal class SceneOverflowIndex {
    var moving: ((SceneNode) -> Boolean)? = null
    var reading: HashMap<Int, ReadingRow?>? = null
    private var overflowingNodes: HashSet<Int>? = null
    private var overflowAncestors: HashSet<Int>? = null
    private var ancestorsDirty: Boolean = false
    private var manualMode: Boolean = true
    private var manualRev: Long = Long.MIN_VALUE
    private var manualCount: Int = -1

    fun clear() {
        overflowingNodes?.clear()
        overflowAncestors?.clear()
        ancestorsDirty = false
        manualRev = Long.MIN_VALUE
        manualCount = -1
    }

    fun onRemove(id: Int) {
        if (overflowingNodes?.remove(id) == true || overflowAncestors?.contains(id) == true) {
            ancestorsDirty = true
        }
    }

    fun markDirtyOnTopologyChange(id: Int, parentChanged: Boolean, clipOrScrollChanged: Boolean) {
        if ((parentChanged && (overflowAncestors?.contains(id) == true || overflowingNodes?.contains(id) == true)) ||
            (clipOrScrollChanged && !overflowingNodes.isNullOrEmpty())
        ) {
            ancestorsDirty = true
        }
    }

    fun beginDelta() {
        manualMode = false
    }

    fun finishDelta(
        scene: SceneState,
        childTouched: ArrayList<Int>?,
        parentTouched: ArrayList<Int>?,
        oldEntries: ArrayList<SceneEntry>?,
    ) {
        if (childTouched != null) {
            for (id in childTouched) scene.nodes[id]?.let { refreshNode(scene, it) }
        }
        if (parentTouched != null) {
            for (pid in parentTouched) {
                val p = scene.nodes[pid] ?: continue
                for (cid in p.children) scene.nodes[cid]?.let { refreshNode(scene, it) }
            }
        }
        if (oldEntries != null) {
            for (e in oldEntries) if (e.nodeId != 0) scene.nodes[e.nodeId]?.let { refreshNode(scene, it) }
        }
        if (scene.entries.isNotEmpty()) {
            for (e in scene.entries) if (e.nodeId != 0) scene.nodes[e.nodeId]?.let { refreshNode(scene, it) }
        }
    }

    internal fun refreshNode(scene: SceneState, c: SceneNode) {
        val pid = c.parentId
        val p = if (pid != 0) scene.nodeById(pid) else null
        val overflows = p != null && !p.isScrollable && !p.clipEnabled && c.width > 0f && c.height > 0f && run {
            val cx0 = c.x + (scene.columnOf(c.id)?.colX ?: 0f)
            val cy0 = c.y
            cx0 < -1e-3f || cy0 < -1e-3f || cx0 + c.width > p.width + 1e-3f || cy0 + c.height > p.height + 1e-3f
        }
        val changed = if (overflows) {
            (overflowingNodes ?: HashSet<Int>(4).also { overflowingNodes = it }).add(c.id)
        } else {
            val ov = overflowingNodes
            ov != null && ov.isNotEmpty() && ov.remove(c.id)
        }
        if (changed) ancestorsDirty = true
    }

    fun isOverflowAncestor(scene: SceneState, id: Int): Boolean {
        if (manualMode && (manualRev != scene.revision || manualCount != scene.nodes.size)) {
            overflowingNodes?.clear()
            for (c in scene.nodes.values) refreshNode(scene, c)
            ancestorsDirty = true
            manualRev = scene.revision
            manualCount = scene.nodes.size
        }
        val ov = overflowingNodes
        if (ov == null || ov.isEmpty()) return false
        if (ancestorsDirty) {
            val ancs = overflowAncestors ?: HashSet<Int>(8).also { overflowAncestors = it }
            ancs.clear()
            for (cid in ov) {
                var ancId = scene.nodes[cid]?.parentId ?: 0
                var depth = 0
                while (ancId != 0 && depth < MAX_SCENE_DEPTH) {
                    val anc = scene.nodes[ancId] ?: break
                    if (anc.isScrollable || anc.clipEnabled) break
                    if (!ancs.add(ancId)) break
                    ancId = anc.parentId
                    depth++
                }
            }
            ancestorsDirty = false
        }
        return overflowAncestors?.contains(id) == true
    }
}

private fun ensureOverflowIndex(scene: SceneState): SceneOverflowIndex =
    (scene.overflowState as? SceneOverflowIndex) ?: SceneOverflowIndex().also { scene.overflowState = it }

internal fun sceneOverflowClear(scene: SceneState) {
    (scene.overflowState as? SceneOverflowIndex)?.clear()
}

internal fun sceneOverflowOnRemove(scene: SceneState, id: Int) {
    (scene.overflowState as? SceneOverflowIndex)?.onRemove(id)
}

internal fun sceneOverflowMarkDirtyOnTopology(
    scene: SceneState,
    id: Int,
    parentChanged: Boolean,
    clipOrScrollChanged: Boolean,
) {
    (scene.overflowState as? SceneOverflowIndex)?.markDirtyOnTopologyChange(id, parentChanged, clipOrScrollChanged)
}

internal fun sceneOverflowBeginDelta(scene: SceneState) {
    ensureOverflowIndex(scene).beginDelta()
}

internal fun sceneOverflowRefreshNode(scene: SceneState, node: SceneNode) {
    ensureOverflowIndex(scene).refreshNode(scene, node)
}

internal fun sceneOverflowFinishDelta(
    scene: SceneState,
    childTouched: ArrayList<Int>?,
    parentTouched: ArrayList<Int>?,
    oldEntries: ArrayList<SceneEntry>?,
) {
    ensureOverflowIndex(scene).finishDelta(scene, childTouched, parentTouched, oldEntries)
}

internal fun sceneOverflowIsAncestor(scene: SceneState, id: Int): Boolean =
    ensureOverflowIndex(scene).isOverflowAncestor(scene, id)

internal class ReadingRow(port: SceneNode, row: SceneNode) {
    val owner = ScrollOwner(port)
    val width = port.width
    val id = row.id
    val token = row.inputIdentity()
    val offset = port.scrollY - row.y
}

internal fun SceneState.trackScrollMotion(moving: (SceneNode) -> Boolean) {
    ensureOverflowIndex(this).moving = moving
}

internal fun SceneState.beginReadingRows(whole: Boolean) {
    val index = overflowState as? SceneOverflowIndex ?: return
    index.reading?.clear()
    if (whole) for (id in scrollableIds) nodes[id]?.let { index.remember(this, it) }
}

// Either the list or its rows can arrive first in a partial publication.
internal fun SceneState.rememberReadingRow(node: SceneNode, width: Float) {
    if (scrollableIds.isEmpty()) return
    val index = overflowState as? SceneOverflowIndex ?: return
    if (node.isScrollable && node.width != width) index.remember(this, node)
    val parent = nodeById(node.parentId) ?: return
    if (parent.isScrollable && parent.lastApplyStamp != applyStamp) {
        index.remember(this, parent)
    }
}

private fun SceneState.plainList(node: SceneNode) =
    node.kind == KIND_SCROLL && node.isScrollable && !node.reportsScrollX && node.width > 0f && node.height > 0f &&
        !(SCROLL_ZOOM && node.zooms) && !(LIST_PLACEMENT && placements.owns(node)) &&
        !(SCROLL_SNAP && node.scrollFlags.toInt() and 32 != 0)

private fun SceneOverflowIndex.remember(scene: SceneState, port: SceneNode) {
    if (port.scrollY <= 0f || !scene.plainList(port) || reading?.containsKey(port.id) == true) return
    val saved = reading ?: HashMap<Int, ReadingRow?>().also { reading = it }
    saved[port.id] = null
    if (moving?.invoke(port) == true) return
    var first: SceneNode? = null
    for (id in port.children) {
        val row = scene.nodeById(id) ?: continue
        if (row.height <= 0f || row.width <= 0f || row.y + row.height <= port.scrollY ||
            row.y >= port.scrollY + port.height) continue
        if (first == null || row.y < first.y) first = row
    }
    if (first != null) saved[port.id] = ReadingRow(port, first)
}

internal fun SceneState.restoreReadingRows(): Boolean {
    val saved = (overflowState as? SceneOverflowIndex)?.reading ?: return false
    var moved = false
    for ((id, anchor) in saved) {
        val port = nodes[id] ?: continue
        if (anchor == null || port.width == anchor.width || !anchor.owner.matches(port) ||
            !plainList(port) || wroteScroll(id, false)) continue
        val row = nodes[anchor.id] ?: continue
        if (row.inputToken !== anchor.token || row.parentId != id || row.height <= 0f || row.width <= 0f) continue
        val offset = minOf(anchor.offset, (row.height - 1f).coerceAtLeast(0f))
        val y = (row.y + offset).coerceIn(0f, port.maxScrollY)
        if (y == port.scrollY) continue
        port.scrollY = y
        oweScrollReport(port)
        moved = true
    }
    saved.clear()
    return moved
}
