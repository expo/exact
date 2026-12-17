@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.widget.OverScroller
import java.nio.ByteBuffer

internal const val LIST_REVEALS = false

internal fun readListReveals(buf: ByteBuffer): ByteBuffer? = null
internal fun SceneState.revealRows(
    buf: ByteBuffer,
    fingerDown: Boolean,
    dragId: Int,
    reportDrag: (SceneNode) -> Unit,
    glideId: Int,
    stopGlide: () -> Unit,
    move: (SceneNode, Float, Float, ListLanding?) -> Unit,
) {}

internal fun startListScroll(scroller: OverScroller, node: SceneNode, x: Float, y: Float, density: Float) {}

internal fun MutableMap<Int, Pair<Int, Boolean>>.nextDeferred(
    current: Int, generation: Int, across: Boolean, incoming: Int, defer: Boolean,
): Int = 0

internal fun SceneState.canReplayScroll(node: SceneNode, root: Int): Boolean = false

internal fun SceneState.glideOwner(hit: CanvasHitResult?, id: Int, root: Int): SceneNode? = null

internal fun SceneState.takePendingScroll(pending: MutableMap<Int, Pair<Int, Boolean>>, root: Int): SceneNode? = null
