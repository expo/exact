@file:Suppress("UNUSED_PARAMETER")
package exact.android

import java.nio.ByteBuffer

internal const val FILE_DROPS = false
typealias DropHost = SelectHost
internal val SceneState.dropFilters: Map<Int, String> get() = emptyMap()
internal fun SceneState.clearDrops() {}
internal fun SceneState.readDrops(buf: ByteBuffer) {}
internal fun ExactCanvasView.installDrops() {}
internal fun HashSet<Int>.includeDrop(node: SceneNode, x: Float, y: Float) {}
