@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER", "UnusedReceiverParameter")
package exact.android

// The build deletes this file's class, so each call must inline.
internal const val TILE_REORDER = false

internal inline fun SceneState.isTileGrid(list: Int): Boolean = false

internal inline fun SceneState.isTile(handle: SceneNode): Boolean = false

internal inline fun SceneState.tileScroller(grid: SceneNode, root: Int): SceneNode = grid
