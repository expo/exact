package exact.android

internal const val TILE_REORDER = false

internal fun SceneState.isTileGrid(list: Int): Boolean = false

internal fun SceneState.isTile(handle: SceneNode): Boolean = false

internal fun SceneState.tileScroller(grid: SceneNode, root: Int): SceneNode = grid
