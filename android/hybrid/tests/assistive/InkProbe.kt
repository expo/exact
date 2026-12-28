package exact.android

import android.app.Activity
import android.app.Instrumentation
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import android.view.PixelCopy
import exact.android.images.ImageStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.ceil

private const val ROW = 72f

// Bits of `SceneNode.textFlags`.
private const val ITALIC = 2
private const val HAS_COLOR = 16
private const val NOWRAP = 64

/** The ink of an italic letter reaches past its advance, which is what its box and the box around it measure. */
internal fun Instrumentation.checkInk(activity: Activity) {
    val whole = listOf("a label", "a nowrap label", "a faded label")
    val names = whole + listOf("a label that hides its overflow", "a line wider than its box")
    val density = activity.resources.displayMetrics.density
    val measurer = TextMeasurer(density)
    val scene = SceneState()
    val image = Bitmap.createBitmap(
        (120 * density).toInt(), (ROW * names.size * density).toInt(), Bitmap.Config.ARGB_8888,
    )
    val captured = CountDownLatch(1)
    var boxRight = 0
    var inkRight = 0
    runOnMainSync {
        fun label(id: Int) = SceneNode(id).apply {
            parentId = id - 1
            kind = KIND_TEXT
            text = "f"
            fontSize = 48f
            textFlags = ITALIC or HAS_COLOR
            textColor = Color.BLACK
            height = 60f
        }
        val paint = measurer.drawPaintFor(label(0), Color.BLACK)
        val advance = ceil(paint.measureText("f")) / density
        boxRight = ((20f + advance) * density).toInt()
        val free = Bitmap.createBitmap(image.width, (ROW * density).toInt(), Bitmap.Config.ARGB_8888)
        Canvas(free).drawText("f", 20f * density, 56f * density, paint)
        inkRight = (0 until free.width).last { x -> (0 until free.height).any { Color.alpha(free.getPixel(x, it)) > 128 } }
        check(inkRight > boxRight) { "The font's f ends at $inkRight, inside its box, which ends at $boxRight" }

        // The direct children of a scroller are recorded one by one.
        scene.roots = intArrayOf(1)
        scene.nodes[1] = SceneNode(1).apply {
            flags = FLAG_SCROLLS
            width = 120f
            height = ROW * names.size
            contentHeight = height
            children = IntArray(names.size) { 10 * (it + 1) }
        }
        for (row in names.indices) {
            val box = SceneNode(10 * (row + 1)).apply {
                parentId = 1
                x = 20f
                y = ROW * row
                width = advance
                height = 60f
                children = intArrayOf(id + 1)
                if (row == 2) opacity = 0.9f
            }
            scene.nodes[box.id] = box
            scene.nodes[box.id + 1] = label(box.id + 1).apply {
                width = advance
                if (row > 0) textFlags = textFlags or NOWRAP
                clipEnabled = row == 3
                if (row == 4) text = "ff"
            }
        }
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
    for ((row, name) in names.withIndex()) {
        val top = (ROW * row * density).toInt()
        val last = (0 until image.width).lastOrNull { x ->
            (top until top + (ROW * density).toInt()).any { Color.red(image.getPixel(x, it)) < 128 }
        }
        check(last != null && if (row < whole.size) last >= inkRight - 1 else last <= boxRight) {
            "The ink of $name ends at $last. The letter ends at $inkRight and its box at $boxRight"
        }
    }
}

internal fun checkGlyphShadow(scene: SceneState, pixels: Bitmap, px: (Int) -> Int, draw: (SceneNode, Float?) -> Unit) {
    val label = SceneNode(100).apply {
        kind = KIND_TEXT
        text = "78"
        fontSize = 26f
        width = 40f
        height = 40f
        textFlags = HAS_COLOR
        textColor = Color.BLACK
    }
    scene.nodes[label.id] = label
    scene.roots = intArrayOf(label.id)
    draw(label, null)
    val plain = pixels.copy(Bitmap.Config.ARGB_8888, false)

    draw(label, 0f)
    var inkPixels = 0
    for (y in 0 until px(40)) for (x in 0 until px(40)) {
        val ink = plain.getPixel(x, y)
        check(pixels.getPixel(x, y) == ink)
        val shade = pixels.getPixel(x + px(48), y)
        if (Color.alpha(ink) > 200) {
            check(Color.red(shade) == 255 && Color.alpha(shade) > 180) { "Missing glyph shadow at $x,$y" }
            inkPixels++
        } else if (ink == 0) check(shade == 0) { "Shadow outside the glyph at $x,$y" }
    }
    check(inkPixels > 10)
    draw(label, 3f)
    check((0 until px(40)).any { y ->
        (0 until px(40)).any { x ->
            plain.getPixel(x, y) == 0 && Color.alpha(pixels.getPixel(x + px(48), y)) > 20
        }
    }) { "Blur did not reach beyond the glyphs" }
    draw(label, null)
    check(pixels.sameAs(plain)) { "Cleared shadow still visible" }
    scene.nodes.remove(label.id)
}
