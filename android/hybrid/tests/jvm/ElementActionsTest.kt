package exact.android

import android.content.Context
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import java.nio.ByteBuffer
import java.nio.ByteOrder

private fun expectEqual(expected: Any?, actual: Any?, what: String) =
    check(expected == actual) { "$what: expected $expected, got $actual" }

/** TalkBack lists the actions of an element, and running one presses the button it names. */
internal fun testElementActions() {
    val view = ExactCanvasView(Context()).apply { setSizeForTest(200, 200) }
    val scene = SceneState().apply { roots = intArrayOf(1) }
    fun button(id: Int, y: Float) =
        NativeViewHostTest.addNode(scene, id, 1, KIND_BUTTON, y = y, h = 40f, flags = FLAG_PRESSABLE)
    NativeViewHostTest.addNode(scene, 1, w = 200f, h = 200f, children = intArrayOf(2, 3, 4, 5))
    val boxes = NativeViewHostTest.addNode(scene, 2, 1, KIND_TEXT, h = 40f).apply { text = "2 boxes" }
    val reset = button(3, 50f).apply { label = "Reset" }
    button(4, 100f).apply { text = "Clear" }
    val crates = NativeViewHostTest.addNode(scene, 5, 1, KIND_TEXT, y = 150f, h = 40f).apply { text = "3 crates" }
    // The buttons 4, 3 and 9, of which the last is gone.
    val record = ByteBuffer.allocate(18).order(ByteOrder.LITTLE_ENDIAN)
    record.put(0x23).putInt(3).putInt(4).putInt(3).putInt(9).put(0).flip()
    scene.readElementActions(boxes, record)
    expectEqual(1, record.remaining(), "the record ends before the next one")
    record.rewind()
    scene.readElementActions(crates, record)

    val presses = mutableListOf<Pair<Int, Int>>()
    val ax = CanvasAccessibility(view, scene, GestureController(), { _, id, generation -> presses += id to generation }, { _, _ -> })
    fun actions(): List<AccessibilityAction> =
        ax.createAccessibilityNodeInfo(2)!!.actionList.filter { it.label != null }
    fun expect(vararg names: String) =
        expectEqual(names.toList(), actions().map { it.label.toString() }, "the offered actions")

    expect("Clear", "Reset")
    val run = actions().last().id
    expectEqual(true, ax.performAction(2, run, null), "run Reset")
    expectEqual(listOf(3 to reset.generation), presses, "Reset is pressed")

    // The button that took the place of the one TalkBack read is not pressed.
    ax.createAccessibilityNodeInfo(5)
    reset.generation++
    expectEqual(false, ax.performAction(2, run, null), "run an earlier action")
    expect("Clear", "Reset")
    expectEqual(false, ax.performAction(5, run, null), "run the earlier action of another element")
    expectEqual(true, ax.performAction(2, run, null), "run the new action")

    val flags = reset.flags
    val width = reset.width
    for (hide in listOf<() -> Unit>(
        { reset.flags = flags or FLAG_DISABLED }, { reset.flags = flags or FLAG_COVERED },
        { reset.flags = flags or FLAG_AX_HIDDEN }, { reset.inert = true }, { reset.width = 0f },
        { reset.flags = flags or FLAG_DIALOG_ROOT },
    )) {
        hide()
        expect("Clear")
        expectEqual(false, ax.performAction(2, run, null), "run an action that is gone")
        reset.flags = flags
        reset.inert = false
        reset.width = width
    }
    expectEqual(2, presses.size, "presses")

    scene.readElementActions(boxes, ByteBuffer.wrap(byteArrayOf(0)))
    expect()
}
