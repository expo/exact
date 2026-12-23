package exact.android

import android.content.res.Resources
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo

internal const val LINK_ROLES = true

// The system ID is stable. The canvas language can change between requests.
private val linkLabel = Resources.getSystem().getIdentifier("granularity_label_link", "string", "android")

internal fun describeLink(info: AccessibilityNodeInfo, view: View) {
    val label = view.resources.getText(linkLabel, "link")
    info.extras.putCharSequence("AccessibilityNodeInfo.roleDescription", label)
}
