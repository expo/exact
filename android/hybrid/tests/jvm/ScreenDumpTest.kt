package exact.android

import android.graphics.Rect
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import java.io.PrintWriter
import java.io.StringWriter
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** A page with a password field, and a popover in a window of its own. The canvases have two pixels to the dp. */
fun testScreenDump(create: (SceneState) -> ExactCanvasView) {
    val page = SceneState()
    page.publish(1, true, listOf(
        ToggleBox(1, 0, listOf(0f, 0f, 200f, 200f), children = listOf(2, 4)),
        ToggleBox(2, 1, listOf(10f, 20f, 100f, 30f), KIND_BUTTON, FLAG_PRESSABLE, listOf(3)),
        ToggleBox(3, 2, listOf(0f, 0f, 100f, 30f), KIND_TEXT),
        ToggleBox(4, 1, listOf(0f, 60f, 50f, 20f), KIND_TEXT),
    ))
    page.nodes.getValue(2).testId = "save"
    page.nodes.getValue(3).text = "Save"
    page.nodes.getValue(4).text = "one\ntwo"
    val menu = SceneState()
    menu.publish(1, true, listOf(ToggleBox(1, 0, listOf(0f, 0f, 100f, 30f), KIND_TEXT)))
    menu.nodes.getValue(1).apply { testId = "rename"; text = "Rename" }

    val canvas = create(page)
    val window = FrameLayout(canvas.context)
    window.addView(canvas)
    window.addView(object : View(canvas.context) {
        override fun createAccessibilityNodeInfo() = AccessibilityNodeInfo.obtain(this).apply {
            isVisibleToUser = true
            isPassword = true
            viewIdResourceName = "org.example:id/secret"
            text = "hunter2"
            setBoundsInScreen(Rect(0, 200, 400, 260))
        }
    })
    val out = StringWriter()
    dumpScreen(PrintWriter(out), listOf(window, create(menu)))
    requireHybridEquals(
        """
        |  element [20,40][220,100] testId="save" text="Save"
        |  element [20,40][220,100] testId="" text="Save"
        |  element [0,120][100,160] testId="" text="one two"
        |  element [0,200][400,260] testId="secret" text=""
        |  element [0,0][200,60] testId="rename" text="Rename"
        |""".trimMargin(),
        out.toString(),
        "the dump",
    )
}

/** What `exact press android` answers. [presses] has the node of each press that the canvas sent. */
fun testElementPresses(presses: List<Int>, create: (SceneState) -> ExactCanvasView) {
    val owner = PressOwner("press")
    try {
        val done = listOf("done")
        fun press(error: String?) = owner.perform {
            owner.execute { if (error != null) owner.noteRefusal(error) }
            // A task posted on another thread before the call returns belongs to another turn.
            owner.submitSync { owner.execute { owner.noteRefusal("timer") } }
            done
        }
        requireHybridEquals(listOf("refused", "overflow"), press("overflow"), "the press's own refusal")
        requireHybridEquals(done, press(null), "an unrelated refusal")
        requireHybridEquals(done, owner.perform { done }, "a picker with no owner task")
        // A turn that nothing drained left its error to the drain of the press.
        var left = "colour scheme refused"
        fun drain() = left.takeIf { it.isNotEmpty() }?.let { left = ""; owner.noteRefusal(it) }
        requireHybridEquals(done, owner.perform({ drain() }) { owner.execute { drain() }; done }, "an earlier refusal")
    } finally {
        owner.close {}
    }

    val scene = SceneState()
    scene.publish(1, true, listOf(
        ToggleBox(1, 0, listOf(0f, 0f, 200f, 200f), children = listOf(2, 3, 4, 5)),
        ToggleBox(2, 1, listOf(0f, 0f, 100f, 30f), KIND_TEXT),
        ToggleBox(3, 1, listOf(0f, 40f, 100f, 30f), KIND_BUTTON, FLAG_PRESSABLE),
        ToggleBox(4, 1, listOf(0f, 80f, 100f, 30f), KIND_BUTTON, FLAG_PRESSABLE),
        ToggleBox(5, 1, listOf(0f, 120f, 100f, 30f), KIND_TEXT, FLAG_AX_HIDDEN),
    ))
    fun node(id: Int) = scene.nodes.getValue(id)
    node(2).apply { testId = "qty"; text = "3" }
    node(3).apply { testId = "reset"; label = "Reset quantity" }
    node(4).label = "Break"
    node(5).apply { testId = "unread"; text = "Hidden" }
    val record = ByteBuffer.allocate(13).order(ByteOrder.LITTLE_ENDIAN).put(0x23).putInt(2).putInt(3).putInt(4)
    scene.readElementActions(node(2), record.apply { flip() })
    val page = create(scene)
    var windows = listOf<View>(page)
    fun expect(testId: String, name: String?, vararg answer: String) =
        requireHybridEquals(answer.toList(), pressElement(testId, name, windows, page), "press $testId $name")

    expect("qty", "Zero", "unoffered", "Reset quantity", "Break")
    expect("none", "Break", "missing")
    expect("unread", "Break", "hidden")
    expect("qty", null, "unpressable")
    requireHybridEquals(emptyList<Int>(), presses, "a refused press")
    expect("qty", "Break", "done")
    expect("reset", null, "done")
    requireHybridEquals(listOf(4, 3), presses, "the pressed buttons")
    node(4).label = "Reset quantity"
    expect("qty", "Reset quantity", "ambiguous")
    node(4).label = "Break"
    node(3).flags = FLAG_PRESSABLE or FLAG_DISABLED
    expect("qty", "Reset quantity", "disabled")
    node(3).label = "Reset\nquantity"
    expect("qty", "Reset quantity", "disabled")
    expect("reset", null, "disabled")
    expect("qty", "Zero", "unoffered", "Break")
    node(3).flags = node(3).flags or FLAG_AX_HIDDEN
    expect("qty", "Reset quantity", "unoffered", "Break")
    windows = listOf(FrameLayout(page.context))
    expect("reset", null, "hidden")
    expect("none", null, "missing")
    requireHybridEquals(2, presses.size, "presses")
}
