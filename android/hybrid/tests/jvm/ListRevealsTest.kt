package exact.android

import java.nio.ByteBuffer

internal fun testListRevealMoves(commands: (Array<out IntArray>) -> ByteBuffer) {
    val scene = SceneState()
    val list = SceneNode(1).apply {
        flags = FLAG_SCROLLS
        width = 300f
        height = 350f
        contentHeight = 1500f
        children = intArrayOf(2)
    }
    scene.nodes[1] = list
    scene.roots = intArrayOf(1)
    val row = SceneNode(2).apply {
        parentId = 1
        y = 1000f
        height = 250f
        width = 300f
    }
    scene.nodes[2] = row
    val moves = mutableListOf<Pair<Float, Boolean>>()
    val owners = mutableListOf<Int>()
    var landing: ListLanding? = null
    val reports = mutableListOf<Int>()
    var stops = 0
    fun run(vararg rows: IntArray, finger: Boolean = false, drag: Int = 0, glide: Int = 0) {
        scene.revealRows(commands(rows), finger, drag, { reports.add(it.id) }, glide, { stops++ }) { owner, x, y, end ->
            check(x == 0f)
            moves.add(y to (end != null))
            owners.add(owner.id)
            landing = end
            owner.scrollY = y
        }
    }
    fun align(block: Int, smooth: Int = 0) = intArrayOf(2, 1, block, 3, smooth, 0)
    requireThrows("invalid alignment") { commands(arrayOf(align(4))) }
    run(align(0, 1))
    requireHybridEquals(1000f to true, moves.single(), "smooth chapter five")
    val firstEnd = checkNotNull(landing)
    row.y = 750.125f
    requireHybridEquals(0f to 750.125f, firstEnd(), "settle at the measured row, without pixel rounding")
    row.y = 750f
    run(align(0))
    requireHybridEquals(750f to false, moves.last(), "instant chapter four")
    run(align(3))
    run(align(0), glide = 3)
    requireHybridEquals(0, stops, "stationary row leaves another glide alone")
    run(align(0, 1), glide = 1)
    requireHybridEquals(1, stops, "a replacement at the current position stops the previous glide")
    requireHybridEquals(2, moves.size, "aligned rows need no new move")
    run(align(1, 1), align(2))
    requireHybridEquals(listOf(700f to false, 650f to false), moves.takeLast(2), "ordered alignment")
    run(intArrayOf(2, 2, (-7f).toBits(), 0, 0, 0))
    requireHybridEquals(743f to false, moves.last(), "signed offset")
    run(intArrayOf(1, 0, 20 * 64, 0, 0, 0), intArrayOf(2, 0, 5 * 64, 0, 0, 0), align(0))
    requireHybridEquals(725f to false, moves.last(), "scroll padding and row margin")
    row.y = 1250f
    run(align(0))
    requireHybridEquals(1150f to false, moves.last(), "last chapter clamps to the extent")
    val count = moves.size
    row.y = 0f
    list.flags = FLAG_SCROLLS or FLAG_COVERED
    run(align(0))
    list.flags = FLAG_SCROLLS
    row.inert = true
    run(align(0))
    scene.nodes.remove(row.id)
    run(align(0))
    requireHybridEquals(count, moves.size, "no reveal of covered, inert or removed rows")
    scene.nodes[2] = row
    row.inert = false
    row.y = 1000f
    list.scrollY = 0f
    list.y = 500f
    list.parentId = 3
    val outer = SceneNode(3).apply {
        flags = FLAG_SCROLLS
        width = 300f
        height = 400f
        contentHeight = 2000f
        children = intArrayOf(1)
    }
    scene.roots = intArrayOf(3)
    run(align(0, 1))
    scene.nodes[3] = outer
    for (flag in listOf(FLAG_DIALOG_ROOT, FLAG_COVERED)) {
        outer.flags = FLAG_SCROLLS or flag
        run(align(0, 1))
    }
    outer.flags = FLAG_SCROLLS
    outer.inert = true
    run(align(0, 1))
    outer.inert = false
    outer.opacity = 0f
    run(align(0, 1))
    outer.opacity = 1f
    requireHybridEquals(count, moves.size, "an unavailable ancestor prevents even the inner move")
    run(align(0, 1), finger = true, drag = 1)
    requireHybridEquals(listOf(1), reports, "drag restores its own virtual window")
    requireHybridEquals(count, moves.size, "no reveal fights the drag")
    run(align(0, 1), finger = true)
    requireHybridEquals(listOf(1000f to false, 500f to false), moves.takeLast(2), "touch keeps the scroller")
    list.scrollY = 0f
    outer.scrollY = 0f
    run(align(0, 1))
    requireHybridEquals(listOf(1, 3), owners.takeLast(2), "inner scroll precedes outer")
    requireHybridEquals(listOf(1000f to false, 500f to true), moves.takeLast(2), "only outer scroll glides")
    val end = checkNotNull(landing)
    list.y = 525.25f
    requireHybridEquals(0f to 525.25f, end(), "landing follows the measured list")
    row.y += 15f
    requireHybridEquals(0f to 540.25f, end(), "landing uses the settled inner offset")
    // A vertical row can also reveal its list inside a horizontal strip.
    list.x = 450f
    outer.contentWidth = 1200f
    outer.reportsScrollX = true
    val offsets = mutableListOf<Float>()
    scene.revealRows(commands(arrayOf(align(0))), false, 0, {}, 0, {}) { owner, x, y, _ ->
        if (owner.moveScroll(x, y)) offsets.add(owner.reportOffset)
    }
    requireHybridEquals(listOf(1015f, 450f), offsets, "each owner reports its own axis")
    outer.reportsScrollX = false
    outer.flags = FLAG_SCROLLS or FLAG_COVERED
    check(end() == null)
    outer.flags = FLAG_SCROLLS
    outer.opacity = 0f
    check(end() == null)
    outer.opacity = 1f
    outer.generation++
    check(end() == null)
    outer.generation--
    row.generation++
    check(end() == null)
    val pending = linkedMapOf(
        4 to (0 to false), 2 to (row.generation to false),
        1 to (list.generation to false), 3 to (outer.generation to false),
    )
    check(scene.takePendingScroll(pending, 0) === list)
    check(scene.takePendingScroll(pending, 0) === outer)
    check(pending.isEmpty())
    // The row changed, but its visible owner still owes the offset it reached.
    val hit = CanvasHitResult().apply { trackScroll(outer, end) }
    check(scene.glideOwner(hit, outer.id, 0) === outer)
    outer.generation++
    check(scene.glideOwner(hit, outer.id, 0) == null)
    outer.generation--
    pending[3] = outer.generation to false
    val deferred = pending.nextDeferred(1, list.generation, false, 3, defer = false)
    requireHybridEquals(1, deferred, "an immediate report preserves the other owner's quiet drag")
    check(pending.isEmpty())
    requireHybridEquals(0, pending.nextDeferred(deferred, list.generation, false, 1, defer = false), "settle clears its own drag")
    requireHybridEquals(3, pending.nextDeferred(1, list.generation, false, 3, defer = true), "another deferred report queues the old owner")
    check(scene.takePendingScroll(pending, 0) === list)
    outer.reportsScrollX = true
    pending.nextDeferred(3, outer.generation, true, 1, defer = true)
    check(scene.takePendingScroll(pending, 0) === outer)
    pending.nextDeferred(3, outer.generation, true, 1, defer = true)
    outer.reportsScrollX = false
    check(scene.takePendingScroll(pending, 0) == null && pending.isEmpty())
    fun checkHiddenOwner() {
        pending[1] = list.generation to false
        check(!scene.canReplayScroll(list, 0))
        check(scene.takePendingScroll(pending, 0) == null && pending.isEmpty())
    }
    outer.flags = FLAG_SCROLLS or FLAG_COVERED
    checkHiddenOwner()
    outer.flags = FLAG_SCROLLS or FLAG_DIALOG_ROOT
    checkHiddenOwner()
    check(scene.canReplayScroll(list, outer.id))
    outer.flags = FLAG_SCROLLS
    outer.opacity = 0f
    checkHiddenOwner()
    outer.opacity = 1f
    outer.inert = true
    checkHiddenOwner()
    outer.inert = false
    scene.roots = intArrayOf()
    checkHiddenOwner()
    scene.roots = intArrayOf(3)
    check(scene.canReplayScroll(list, 0))
    pending[1] = list.generation to false
    list.generation++
    check(scene.takePendingScroll(pending, 0) == null && pending.isEmpty())
}
