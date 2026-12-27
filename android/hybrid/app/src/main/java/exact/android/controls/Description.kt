package exact.android

import android.view.accessibility.AccessibilityNodeInfo
import java.nio.ByteBuffer

internal const val DESCRIPTIONS = true

private const val TAG = 0x2a

open class DescribedNode : DecoratedNode() {
    /** The text of `aria-description`, or of the elements that `aria-describedby` names. */
    internal var description = ""
}

internal fun SceneState.readDescription(node: SceneNode, buf: ByteBuffer) {
    node.description = ""
    if (buf.get(buf.position()).toInt() != TAG) return
    buf.get()
    node.description = readUtf8(buf)
}

internal fun SceneNode.forgetDescription() {
    description = ""
}

/**
 * The tooltip is a text of its own beside the name, the state and the hint. The hint of a field is
 * its placeholder.
 */
internal fun SceneNode.describe(info: AccessibilityNodeInfo) {
    if (description.isNotEmpty()) info.tooltipText = if (TEXT_LANGUAGE) spoken(description) else description
}
