package exact.android

internal const val HINT_SIZE = false
internal inline val SceneNode.hintSize: Int get() = 0

@Suppress("UNUSED_PARAMETER")
internal fun ExactFieldHost.FieldBinding.syncHintSize(node: SceneNode, density: Float) {}
