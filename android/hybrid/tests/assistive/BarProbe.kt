package exact.android

import android.app.Activity
import android.content.Intent
import android.graphics.Insets
import android.os.Build
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.FrameLayout
import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

@Suppress("DEPRECATION")
internal fun CanvasProbe.checkStatusBars() {
    val activity = startActivitySync(
        Intent(targetContext, Activity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
    val scene = SceneState()
    val root = SceneNode(1).apply {
        width = 100f
        height = 100f
    }
    scene.nodes[1] = root
    scene.roots = intArrayOf(1)
    scene.entries.add(SceneEntry(1, 1, 0, 0f, 0f, 0, 0, 0, 0, true, false, false, isBackTop = true))
    val modern = Build.VERSION.SDK_INT >= 30
    val status = if (modern) WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS else View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
    val navigation = if (modern) WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS else View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
    fun bars(): Int {
        val window = activity.window
        val flags = if (modern) window.insetsController!!.systemBarsAppearance else window.decorView.systemUiVisibility
        return flags and (status or navigation)
    }
    lateinit var view: ExactCanvasView
    fun frame(label: String, change: () -> Unit) {
        val drawn = CountDownLatch(1)
        onMain {
            change()
            view.viewTreeObserver.registerFrameCommitCallback { drawn.countDown() }
        }
        check(drawn.await(5, TimeUnit.SECONDS)) { "Missing status frame after $label" }
    }
    var dialog: android.app.Dialog? = null
    try {
        frame("launch") {
            activity.window.applyEdgeToEdge(0)
            if (modern) checkThemeBars(android.app.Dialog(activity).window!!, attached = false)
            view = probeCanvas(activity, scene)
            // A video suppresses the preview, but Back still owns the icons.
            view.videoAncestorCheck = { true }
            activity.setContentView(FrameLayout(activity).apply { addView(view) })
        }
        frame("dark header on light page") {
            view.isDarkMode = false
            root.x = (view.width / view.density - root.width) / 2
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x41, 0x43)))
            view.invalidate()
        }
        frame("page reaches the buttons") {
            check(bars() == navigation) { "A header chose icons below its bounds" }
            root.x = 0f
            root.width = view.width / view.density
            root.height = view.height / view.density
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x40, 0x43)))
            view.invalidate()
        }
        frame("remove navigation preference") {
            check(bars() == status) { "The two bars did not take opposite styles" }
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x40)))
            view.invalidate()
        }
        frame("navigation preference alone") {
            check(bars() == (status or navigation)) { "The buttons kept a stale preference" }
            view.isDarkMode = true
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x42)))
            view.invalidate()
        }
        onMain { check(bars() == navigation) { "The buttons changed the status icons" } }
        for (end in listOf("cancel", "unregister", "pause")) {
            var before = 0
            frame("Back start") {
                before = bars()
                view.onPredictiveBackStarted(0, 100f, false)
                val opposite = if (before == status) byteArrayOf(0x41, 0x42) else byteArrayOf(0x40, 0x43)
                scene.readStatus(root, ByteBuffer.wrap(opposite))
                view.invalidate()
            }
            frame(end) {
                check(bars() == before) { "Changed icons while holding Back before $end" }
                when (end) {
                    "cancel" -> view.onPredictiveBackCancelled()
                    "unregister" -> view.onPredictiveBackCallbackUnregistered()
                    else -> view.cancelPredictiveBackImmediate(clearGestureFence = true)
                }
            }
            onMain { check(bars() == (before xor (status or navigation))) { "Stale icons after $end" } }
        }
        onMain { checkNavigationEdges(scene, root, view) }
        if (!modern) return
        var pageFlags = 0
        frame("open dialog") {
            pageFlags = bars()
            val pageDark = pageFlags and status != 0
            val card = SceneNode(2).apply {
                flags = FLAG_DIALOG_ROOT
                width = 100f
                height = 100f
            }
            scene.nodes[2] = card
            scene.readStatus(card, ByteBuffer.wrap(byteArrayOf(if (pageDark) 0x41 else 0x40)))
            view = probeCanvas(activity, scene).apply { renderRootOverride = card.id }
            dialog = android.app.Dialog(activity).apply {
                setContentView(view)
                show()
                window!!.insetsController!!.setSystemBarsAppearance(if (pageDark) status else 0, status)
            }
        }
        onMain {
            val window = dialog!!.window!!
            val flags = window.insetsController!!.systemBarsAppearance
            check((flags and status) != (pageFlags and status))
            checkThemeBars(window, attached = true)
            check(bars() == pageFlags) { "The dialog changed the page's icons" }
        }
    } finally {
        onMain {
            dialog?.dismiss()
            activity.finish()
        }
    }
}

@Suppress("DEPRECATION")
private fun checkNavigationEdges(scene: SceneState, root: SceneNode, view: ExactCanvasView) {
    val probe = StatusProjection()
    val requests = mapOf(root to true)
    fun wins(left: Int = 0, right: Int = 0, bottom: Int = 0): Boolean {
        val bars = Insets.of(left, 0, right, bottom)
        val insets = WindowInsets.Builder().apply {
            if (Build.VERSION.SDK_INT >= 30) setInsets(WindowInsets.Type.navigationBars(), bars)
            else {
                setStableInsets(bars)
                // The keyboard reaches farther into the window than the buttons.
                setSystemWindowInsets(Insets.of(left, 0, right, 300))
            }
        }.build()
        return probe.navigation(requests, scene, view, view.primitives, insets) == true
    }
    val width = view.width
    val height = view.height
    root.width = 24 / view.density
    check(wins(left = 48) && !wins(right = 48)) { "Missed the left buttons" }
    root.x = (width - 24) / view.density
    check(!wins(left = 48) && wins(right = 48)) { "Missed the right buttons" }
    root.x = 0f
    root.width = width / view.density
    view.layout(48, 0, width - 48, height)
    check(wins(left = 48) && wins(right = 48)) { "Missed a reserved side inset" }
    view.layout(49, 0, width - 49, height)
    check(!wins(left = 48) && !wins(right = 48)) { "The page chose buttons across a gap" }
    view.layout(0, 0, width, height - 48)
    check(wins(bottom = 48)) { "Missed the last pixel beside a reserved inset" }
    view.layout(0, 0, width, height - 128)
    check(!wins(bottom = 48)) { "The page chose buttons below a native tab bar" }
    val parent = view.parent as View
    parent.offsetTopAndBottom(96)
    check(wins(bottom = 48)) { "Missed the parent's offset into the bar" }
    parent.offsetTopAndBottom(-96)
    view.layout(0, 0, width, height)
}
