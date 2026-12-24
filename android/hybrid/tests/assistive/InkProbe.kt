package exact.android

import android.app.Activity
import android.app.Instrumentation
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import android.view.PixelCopy
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.ceil

/** The ink of an italic letter reaches past its advance, which is what its box and the box around it measure. */
internal fun Instrumentation.checkInk(activity: Activity) {
    val density = activity.resources.displayMetrics.density
    val measurer = TextMeasurer(density)
    val scene = SceneState()
    val image = Bitmap.createBitmap((120 * density).toInt(), (360 * density).toInt(), Bitmap.Config.ARGB_8888)
    val captured = CountDownLatch(1)
    var boxRight = 0
    var inkRight = 0
    runOnMainSync {
        // The direct children of a scroller are recorded one by one.
        scene.roots = intArrayOf(1)
        scene.nodes[1] = SceneNode(1).apply {
            flags = FLAG_SCROLLS
            width = 120f
            height = 360f
            contentHeight = 360f
            children = intArrayOf(10, 20, 30)
        }
        for (row in 0..2) {
            val box = SceneNode(10 * (row + 1)).apply {
                parentId = 1
                x = 20f
                y = 120f * row
                height = 100f
                children = intArrayOf(id + 1)
                if (row == 2) opacity = 0.9f
            }
            val label = SceneNode(box.id + 1).apply {
                parentId = box.id
                kind = KIND_TEXT
                text = "f"
                fontSize = 80f
                textFlags = 2 or if (row > 0) 64 else 0
                textColor = Color.BLACK
                hasTextColor = true
                height = 100f
            }
            val paint = measurer.drawPaintFor(label, Color.BLACK)
            label.width = ceil(paint.measureText("f")) / density
            box.width = label.width
            scene.nodes[box.id] = box
            scene.nodes[label.id] = label
            val free = Bitmap.createBitmap(image.width, image.height, Bitmap.Config.ARGB_8888)
            Canvas(free).drawText("f", 20f * density, 100f * density, paint)
            boxRight = ((box.x + box.width) * density).toInt()
            inkRight = (0 until free.width).last { x -> (0 until free.height).any { Color.alpha(free.getPixel(x, it)) > 128 } }
        }
        check(inkRight > boxRight) { "The font's f ends at $inkRight, inside its box, which ends at $boxRight" }
        val view = ExactCanvasView(
            activity, scene, measurer,
            ImageStore(activity, activity.assets, HttpTransport({ error("no requests") }, false), { it }, {}),
            ExactVectorRenderer(activity.assets), ExactThemeState(),
            onPress = { _, _, _ -> }, onScrollReport = { _, _ -> },
            onGestureCommit = { _, _, _, _, _ -> }, onLocalScroll = {},
        )
        view.setBackgroundColor(Color.WHITE)
        activity.setContentView(view)
        view.viewTreeObserver.registerFrameCommitCallback {
            val origin = IntArray(2)
            view.getLocationInWindow(origin)
            val crop = Rect(0, 0, image.width, image.height).apply { offset(origin[0], origin[1]) }
            PixelCopy.request(activity.window, crop, image, { status ->
                check(status == PixelCopy.SUCCESS) { "Ink capture failed with $status" }
                captured.countDown()
            }, view.handler)
        }
    }
    check(captured.await(5, TimeUnit.SECONDS)) { "Missing ink frame" }
    for ((row, name) in listOf("a label", "a nowrap label", "a faded label").withIndex()) {
        val top = (120 * row * density).toInt()
        val last = (0 until image.width).lastOrNull { x ->
            (top until top + image.height / 3).any { Color.red(image.getPixel(x, it)) < 128 }
        }
        check(last != null && last >= inkRight - 1) {
            "The ink of $name ends at $last, but the letter ends at $inkRight. Its box ends at $boxRight"
        }
    }
}
