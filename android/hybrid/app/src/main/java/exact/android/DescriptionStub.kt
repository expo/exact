@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.view.accessibility.AccessibilityNodeInfo
import java.nio.ByteBuffer

internal const val DESCRIPTIONS = false
internal typealias DescribedNode = DecoratedNode

internal fun SceneState.readDescription(node: SceneNode, buf: ByteBuffer) {}
internal fun SceneNode.forgetDescription() {}
internal fun SceneNode.describe(info: AccessibilityNodeInfo) {}
