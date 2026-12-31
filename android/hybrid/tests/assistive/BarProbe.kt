package exact.android

import android.app.Activity
import android.content.Intent
import android.view.WindowInsetsController
import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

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
    val mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
    lateinit var view: ExactCanvasView
    fun frame(label: String, change: () -> Unit) {
        val drawn = CountDownLatch(1)
        onMain {
            change()
            view.viewTreeObserver.registerFrameCommitCallback { drawn.countDown() }
        }
        check(drawn.await(5, TimeUnit.SECONDS)) { "Missing status frame after $label" }
    }
    fun darkIcons() = activity.window.insetsController!!.systemBarsAppearance and mask != 0
    var dialog: android.app.Dialog? = null
    try {
        frame("launch") {
            checkThemeBars(android.app.Dialog(activity).window!!, attached = false)
            checkThemeBars(activity.window, attached = true)
            view = probeCanvas(activity, scene)
            // A video suppresses the preview, but Back still owns the icons.
            view.videoAncestorCheck = { true }
            activity.setContentView(view)
        }
        for (end in listOf("cancel", "unregister", "pause")) {
            var wasDark = false
            frame("Back start") {
                wasDark = darkIcons()
                view.onPredictiveBackStarted(0, 100f, false)
                scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(if (wasDark) 0x41 else 0x40)))
                view.invalidate()
            }
            frame(end) {
                check(darkIcons() == wasDark) { "Changed icons while holding Back before $end" }
                when (end) {
                    "cancel" -> view.onPredictiveBackCancelled()
                    "unregister" -> view.onPredictiveBackCallbackUnregistered()
                    else -> view.cancelPredictiveBackImmediate(clearGestureFence = true)
                }
            }
            onMain { check(darkIcons() != wasDark) { "Stale icons after $end" } }
        }
        val navigation = WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        fun bars() = activity.window.insetsController!!.systemBarsAppearance and (mask or navigation)
        frame("dark header on light page") {
            view.isDarkMode = false
            activity.window.applySystemBarAppearance(false)
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x41, 0x43)))
            view.invalidate()
        }
        frame("page reaches the buttons") {
            check(bars() == navigation) { "A header chose icons below its bounds" }
            root.width = view.width / view.density
            root.height = view.height / view.density
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x40, 0x43)))
            view.invalidate()
        }
        frame("remove navigation preference") {
            check(bars() == mask) { "The two bars did not take opposite styles" }
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x40)))
            view.invalidate()
        }
        frame("navigation preference alone") {
            check(bars() == (mask or navigation)) { "The buttons kept a stale preference" }
            view.isDarkMode = true
            scene.readStatus(root, ByteBuffer.wrap(byteArrayOf(0x42)))
            view.invalidate()
        }
        onMain { check(bars() == navigation) { "The buttons changed the status icons" } }
        var pageDark = false
        frame("open dialog") {
            pageDark = darkIcons()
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
                window!!.insetsController!!.setSystemBarsAppearance(if (pageDark) mask else 0, mask)
            }
        }
        onMain {
            val flags = dialog!!.window!!.insetsController!!.systemBarsAppearance
            check((flags and mask != 0) != pageDark && darkIcons() == pageDark)
        }
    } finally {
        onMain {
            dialog?.dismiss()
            activity.finish()
        }
    }
}
