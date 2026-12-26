package exact.android

import android.content.Context
import exact.android.NativeViewHostTest.addNode

private fun expectEqual(expected: Any?, actual: Any?, what: String) =
    check(expected == actual) { "$what: expected $expected, got $actual" }

/** A grouped list's title and value: hidden texts in a group that has their words as its name. */
internal fun testNamedGroupIsOneStopWhileItsContentsAreSilent() {
    val ctx = Context().apply { resources.displayMetrics.density = 1f }
    ctx.getAccessibilityManagerForTest().setEnabledForTest(true)
    val canvasView = ExactCanvasView(ctx).apply { setSizeForTest(200, 200) }
    val scene = SceneState()
    addNode(scene, 1, w = 200f, h = 200f, children = intArrayOf(2))
    val pair = addNode(scene, 2, parentId = 1, w = 200f, h = 44f, children = intArrayOf(3))
    pair.role = ROLE_GROUP
    pair.label = "Meaning, Cat"
    addNode(scene, 3, parentId = 2, w = 100f, h = 44f, children = intArrayOf(4))
    val title = addNode(scene, 4, parentId = 3, kind = KIND_TEXT, w = 100f, h = 44f, flags = FLAG_AX_HIDDEN)
    title.text = "Meaning"
    scene.roots = intArrayOf(1)
    val ax = CanvasAccessibility(canvasView, scene, GestureController(), { _, _, _ -> }, { _, _ -> })
    expectEqual(setOf(2), ax.exposedVirtualIds(), "a named group with silent contents is one stop")
    expectEqual("Meaning, Cat", ax.createAccessibilityNodeInfo(2)?.contentDescription, "its name")
    expectEqual(2, ax.getVirtualViewAt(20f, 20f), "touch finds the group")

    title.flags = 0
    ax.markGeometryStale()
    expectEqual(setOf(4), ax.exposedVirtualIds(), "a group with a readable text leaves the stop to it")
    title.flags = FLAG_AX_HIDDEN
    pair.role = ROLE_NONE
    ax.markGeometryStale()
    expectEqual(emptySet<Int>(), ax.exposedVirtualIds(), "a box without a role is no stop")
}
