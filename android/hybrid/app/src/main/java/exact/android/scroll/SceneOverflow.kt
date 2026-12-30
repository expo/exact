package exact.android

internal const val TRACK_OVERFLOW = true

// Track overflow on geometry changes so painting and hit testing need no tree walk on scroll.
internal class SceneOverflowIndex {
    var moving: ((SceneNode) -> Boolean)? = null
    var reading: HashMap<Int, ReadingRow?>? = null
    private var overflowingNodes: HashSet<Int>? = null
    private var overflowAncestors: HashSet<Int>? = null
    /** The same, in order. Every node asks at every frame, and a set would box each number. */
    private var ancestorIds = IntArray(0)
    private var ancestorsDirty: Boolean = false
    private var manualMode: Boolean = true
    private var manualRev: Long = Long.MIN_VALUE
    private var manualCount: Int = -1

    fun clear() {
        overflowingNodes?.clear()
        overflowAncestors?.clear()
        ancestorIds = IntArray(0)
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
            ancestorIds = ancs.toIntArray().apply { sort() }
            ancestorsDirty = false
        }
        return ancestorIds.binarySearch(id) >= 0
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

internal class ReadingRow(port: SceneNode, row: SceneNode, val offset: Float, request: ScrollRequest?) {
    val scrollY = port.scrollY
    val endDue = request != null && request.reportDue && !request.layoutOnly
    val owner = ScrollOwner(port)
    val width = port.width
    val height = port.height
    val id = row.id
    val token = row.inputIdentity()
}

internal fun SceneState.trackScrollMotion(moving: (SceneNode) -> Boolean) {
    ensureOverflowIndex(this).moving = moving
}

internal fun SceneState.beginReadingRows(whole: Boolean, removed: IntArray, renewed: IntArray) {
    val index = overflowState as? SceneOverflowIndex ?: return
    index.reading?.clear()
    if (whole) {
        for (id in scrollableIds) nodes[id]?.let { index.remember(this, it) }
    } else {
        for (id in removed) nodes[id]?.let { rememberReadingRow(it) }
        for (id in renewed) nodes[id]?.let { rememberReadingRow(it) }
    }
}

// Sample each affected list once, before the first change to it or any of its rows.
internal fun SceneState.rememberReadingRow(node: SceneNode) {
    if (scrollableIds.isEmpty()) return
    val index = overflowState as? SceneOverflowIndex ?: return
    if (node.isScrollable) index.remember(this, node)
    var parentId = node.parentId
    repeat(MAX_SCENE_DEPTH) {
        val parent = nodeById(parentId) ?: return
        if (parent.isScrollable) {
            index.remember(this, parent)
            return
        }
        parentId = parent.parentId
    }
}

private fun SceneState.plainList(node: SceneNode) =
    (node.kind == KIND_SCROLL || node.kind == KIND_BOX) && node.isScrollable && !node.reportsScrollX &&
        node.width > 0f && node.height > 0f &&
        !(SCROLL_ZOOM && node.zooms) && !(LIST_PLACEMENT && placements.owns(node)) &&
        !(SCROLL_SNAP && node.scrollFlags.toInt() and 32 != 0)

private fun SceneOverflowIndex.remember(scene: SceneState, port: SceneNode) {
    if (port.scrollY <= 0f || !scene.plainList(port) || reading?.containsKey(port.id) == true) return
    val saved = reading ?: HashMap<Int, ReadingRow?>().also { reading = it }
    saved[port.id] = null
    if (moving?.invoke(port) == true) return
    var first: SceneNode? = null
    var firstTop = port.scrollY + port.height
    // A column can start above the viewport and span the entire document.
    fun visit(parent: SceneNode, origin: Float, depth: Int) {
        if (depth >= MAX_SCENE_DEPTH) return
        for (id in parent.children) {
            val row = scene.nodeById(id) ?: continue
            val top = origin + row.y
            if (top >= firstTop || top + row.height <= port.scrollY ||
                row.height <= 0f || row.width <= 0f || row.unseen) continue
            if (top < port.scrollY && !row.isScrollable && row.children.isNotEmpty()) {
                visit(row, top, depth + 1)
            } else {
                first = row
                firstTop = top
            }
        }
    }
    visit(port, 0f, 0)
    first?.let { saved[port.id] = ReadingRow(port, it, port.scrollY - firstTop, scene.scrollRequests?.get(port.id)) }
}

private fun SceneState.topInList(row: SceneNode, list: Int): Float? {
    var top = row.y
    var parentId = row.parentId
    repeat(MAX_SCENE_DEPTH) {
        if (parentId == list) return top
        val parent = nodeById(parentId) ?: return null
        if (parent.isScrollable) return null
        top += parent.y
        parentId = parent.parentId
    }
    return null
}

internal fun SceneState.restoreReadingRows(): Boolean {
    val saved = (overflowState as? SceneOverflowIndex)?.reading ?: return false
    var moved = false
    for ((id, anchor) in saved) {
        val port = nodes[id] ?: continue
        // The keyboard changes the height alone, and the top edge then stays where it is.
        if (anchor == null || port.width == anchor.width && port.height != anchor.height || !anchor.owner.matches(port) ||
            !plainList(port) || wroteScroll(id, false)) continue
        val row = nodes[anchor.id] ?: continue
        if (row.inputToken !== anchor.token || row.height <= 0f || row.width <= 0f || row.unseen) continue
        val top = topInList(row, id) ?: continue
        val offset = minOf(anchor.offset, (row.height - 1f).coerceAtLeast(0f))
        val y = (top + offset).coerceIn(0f, port.maxScrollY)
        // Bounds may already have clamped this resize. Only an earlier write can owe an end.
        if (y == port.scrollY && y == anchor.scrollY) continue
        port.scrollY = y
        oweScrollReport(port).layoutOnly = !anchor.endDue
        moved = true
    }
    saved.clear()
    return moved
}
