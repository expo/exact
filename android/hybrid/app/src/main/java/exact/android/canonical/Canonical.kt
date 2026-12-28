package exact.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.View
import java.nio.ByteBuffer

internal const val CANONICAL = true

internal object CanonicalNative {
    init {
        System.loadLibrary("exact_canonical")
    }

    @JvmStatic external fun apply(): Long
    @JvmStatic external fun open(): Long
    @JvmStatic external fun close(view: Long)
    @JvmStatic external fun end(view: Long, top: Int)
    @JvmStatic external fun drawings(view: Long, catalogue: ByteArray)
    @JvmStatic external fun picture(view: Long, source: String, width: Int, height: Int, pixels: ByteBuffer)
    @JvmStatic external fun wanted(view: Long): String?
    @JvmStatic external fun letter(view: Long, width: Int, height: Int, pixels: ByteBuffer, edges: FloatArray)
    @JvmStatic external fun scroll(view: Long, node: Int, x: Float, y: Float)
    @JvmStatic external fun refresh(
        view: Long, top: Int, revision: Long, width: Int, height: Int, scale: Float, dark: Boolean, ground: Int,
    ): Boolean
    @JvmStatic external fun shown(view: Long, top: Int): IntArray
    @JvmStatic external fun pixels(view: Long, top: Int, texture: Int, into: ByteBuffer): Boolean
}

internal object CanonicalScenes {
    @JvmStatic external fun join(session: Long, view: Long, apply: Long)
}

internal fun canonicalPage() = CanonicalPage()

/** A session's page, dialogs and sheets as the canonical renderer draws them (LLP 1172.023.007). */
internal class CanonicalPage {
    @Volatile private var view = 0L
    private var opened = false
    /** The tiles that the page for 0 and each dialog or sheet show or can show again, by their textures. */
    private val tiles = HashMap<Int, HashMap<Int, Bitmap>>()
    private var page: ExactCanvasView? = null
    private var given = HashMap<String, Bitmap>()
    private var copy = ByteBuffer.allocateDirect(0)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val fonts = GlyphTextRenderer()
    private val whole = Rect()
    private val round = Path()

    /** Takes the scenes of a session, before it gives the first. */
    fun join(session: Long) {
        val opened = CanonicalNative.open()
        if (opened != 0L) CanonicalScenes.join(session, opened, CanonicalNative.apply())
        view = opened
    }

    /** Ends all of it, once the session is gone. */
    fun close() {
        Handler(Looper.getMainLooper()).post {
            val open = view
            view = 0
            if (open != 0L) CanonicalNative.close(open)
        }
    }

    /** Draws what the host shows over `ground`, or says that it cannot. */
    fun draw(host: ExactCanvasView, canvas: Canvas, ground: Int): Boolean {
        if (view == 0L) return false
        val scene = host.scene
        for (id in scene.scrollableIds) {
            val node = scene.nodeById(id) ?: continue
            CanonicalNative.scroll(view, id, node.scrollX, node.scrollY)
        }
        if (!opened) {
            opened = true
            // An app without vector drawings has no such file.
            val drawings = runCatching { host.context.assets.open("vectors.bin").use { it.readBytes() } }
            drawings.getOrNull()?.let { CanonicalNative.drawings(view, it) }
        }
        givePictures(host)
        val density = host.resources.displayMetrics.density
        giveLetters(density)
        val top = host.renderRootOverride
        val drawn = tiles[top] ?: begin(host, top)
        if (CanonicalNative.refresh(view, top, scene.revision, host.width, host.height, density, host.isDarkMode, ground)) {
            host.postInvalidateOnAnimation()
        }
        if (ground != 0) canvas.drawColor(ground)
        val shown = CanonicalNative.shown(view, top)
        var at = 0
        repeat(shown[at++]) { drawn.remove(shown[at++]) }
        while (at < shown.size) {
            val x = shown[at++].toFloat()
            val y = shown[at++].toFloat()
            val save = canvas.save()
            canvas.clipRect(shown[at++], shown[at++], shown[at++], shown[at++])
            if (shown[at++] == 1) {
                val box = FloatArray(12) { Float.fromBits(shown[at++]) }
                round.rewind()
                val radii = box.copyOfRange(4, 12)
                round.addRoundRect(box[0], box[1], box[2], box[3], radii, Path.Direction.CW)
                canvas.clipPath(round)
            }
            canvas.translate(x, y)
            repeat(shown[at++]) {
                val left = shown[at++]
                val upper = shown[at++]
                val right = shown[at++]
                val bottom = shown[at++]
                val shows = shown[at++]
                // A colour is opaque, so its number is below zero.
                if (shows < 0) {
                    paint.color = shows
                    canvas.drawRect(left.toFloat(), upper.toFloat(), right.toFloat(), bottom.toFloat(), paint)
                } else {
                    val tile = drawn.getOrPut(shows) { tile(top, shows, right - left, bottom - upper) }
                    canvas.drawBitmap(tile, left.toFloat(), upper.toFloat(), null)
                }
            }
            canvas.restoreToCount(save)
        }
        return true
    }

    /** Takes a view that shows `top` until it is gone. The page leaves out what another view shows. */
    private fun begin(host: ExactCanvasView, top: Int): HashMap<Int, Bitmap> {
        if (top == 0) page = host else page?.postInvalidateOnAnimation()
        host.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(of: View) = Unit
            override fun onViewDetachedFromWindow(of: View) {
                host.removeOnAttachStateChangeListener(this)
                tiles.remove(top)
                if (view != 0L) CanonicalNative.end(view, top)
                if (page === host) page = null else page?.postInvalidateOnAnimation()
            }
        })
        return HashMap<Int, Bitmap>().also { tiles[top] = it }
    }

    /** Gives the bitmaps that the store has for the scene and that the view does not have yet. */
    private fun givePictures(host: ExactCanvasView) {
        val scene = host.scene
        for ((url, nodes) in scene.imageNodesByUrl) {
            val picture = nodes.mapNotNull { id -> scene.nodeById(id)?.let(host::imageBitmap) }
                .maxByOrNull { it.width } ?: continue
            val last = given[url]
            if (last != null && last.width >= picture.width) continue
            val bytes = if (picture.config == Bitmap.Config.ARGB_8888) picture else picture.copy(Bitmap.Config.ARGB_8888, false)
            bytes.copyPixelsToBuffer(room(bytes.width * bytes.height * 4))
            CanonicalNative.picture(view, url, bytes.width, bytes.height, copy)
            given[url] = picture
        }
    }

    /** Draws the glyphs in colours of their own that the renderer asks for. */
    private fun giveLetters(density: Float) {
        while (true) {
            val (glyph, size, face) = CanonicalNative.wanted(view)?.split(' ', limit = 3) ?: return
            // A font has such glyphs from Android 13 on, and this draws them from Android 12 on.
            val font = (if (Build.VERSION.SDK_INT >= 31) fonts.resolveApi31Font(face) else null) ?: continue
            paint.textSize = size.toFloat() * density
            val edges = RectF()
            font.getGlyphBounds(glyph.toInt(), paint, edges)
            edges.roundOut(whole)
            if (whole.isEmpty) continue
            val picture = Bitmap.createBitmap(whole.width(), whole.height(), Bitmap.Config.ARGB_8888)
            val at = floatArrayOf(-whole.left.toFloat(), -whole.top.toFloat())
            Canvas(picture).drawGlyphs(intArrayOf(glyph.toInt()), 0, at, 0, 1, font, paint)
            picture.copyPixelsToBuffer(room(whole.width() * whole.height() * 4))
            val points = floatArrayOf(
                whole.left / density, whole.top / density, whole.right / density, whole.bottom / density,
            )
            CanonicalNative.letter(view, whole.width(), whole.height(), copy, points)
        }
    }

    private fun room(size: Int): ByteBuffer {
        if (copy.capacity() != size) copy = ByteBuffer.allocateDirect(size)
        copy.rewind()
        return copy
    }

    private fun tile(top: Int, texture: Int, width: Int, height: Int): Bitmap {
        room(width * height * 4)
        val tile = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        if (CanonicalNative.pixels(view, top, texture, copy)) tile.copyPixelsFromBuffer(copy)
        return tile
    }
}
