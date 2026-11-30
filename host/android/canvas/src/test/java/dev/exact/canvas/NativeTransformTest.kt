package dev.exact.canvas

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.RectF
import android.graphics.RenderNode
import java.nio.IntBuffer
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Op 28 draws a hosted native `RenderNode`. Pure translations still snap to whole device pixels,
 * while scale / rotation / skew matrices must stay intact instead of being replaced by a pure
 * translation (which left native views unscaled inside a shrunk clip rect).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class NativeTransformTest {
    private fun f(v: Float) = v.toRawBits()
    private fun op1(sx: Float, ky: Float, kx: Float, sy: Float, tx: Float, ty: Float) =
        intArrayOf(1, f(sx), f(ky), f(kx), f(sy), f(tx), f(ty))
    private fun op28(id: Int, x: Float, y: Float, w: Float, h: Float) =
        intArrayOf(28, id, 0, f(x), f(y), f(w), f(h)) + IntArray(8) + intArrayOf(0)

    private fun replayNative(ops: IntArray, node: RenderNode, origins: PaintedOrigins? = null): Matrix {
        val player = Player(emptyMap()).apply {
            width = 200; height = 200
            native = { id -> if (id == 7) node else null }
            this.origins = origins
        }
        val drawn = Matrix()
        var drew = false
        val canvas = object : Canvas(Bitmap.createBitmap(200, 200, Bitmap.Config.ARGB_8888)) {
            @Suppress("DEPRECATION")
            override fun drawRenderNode(renderNode: RenderNode) {
                getMatrix(drawn)
                drew = true
            }
        }
        player.replay(canvas, IntBuffer.wrap(ops), 0, ops.size)
        assertTrue("op 28 must draw the native RenderNode", drew)
        return drawn
    }

    @Test fun pureTranslationStillSnapsToWholePixels() {
        val node = RenderNode("native").apply { setPosition(0, 0, 40, 40) }
        val origins = PaintedOrigins().apply { hasHostedViews = true }
        val ops = op1(1f, 0f, 0f, 1f, 10.4f, 20.6f) + op28(7, 5f, 3f, 40f, 40f)
        val drawn = replayNative(ops, node, origins)

        val v = FloatArray(9); drawn.getValues(v)
        assertEquals(1f, v[Matrix.MSCALE_X], 1e-4f)
        assertEquals(1f, v[Matrix.MSCALE_Y], 1e-4f)
        assertEquals(15f, v[Matrix.MTRANS_X], 1e-4f)
        assertEquals(24f, v[Matrix.MTRANS_Y], 1e-4f)

        val fromOrigins = Matrix()
        assertTrue(origins.transform(node, fromOrigins))
        val ov = FloatArray(9); fromOrigins.getValues(ov)
        assertEquals(15f, ov[Matrix.MTRANS_X], 1e-4f)
        assertEquals(24f, ov[Matrix.MTRANS_Y], 1e-4f)
    }

    @Test fun scaleAndRotateMatricesArePreservedOnNativeViews() {
        val node = RenderNode("native").apply { setPosition(0, 0, 40, 40) }
        val origins = PaintedOrigins().apply { hasHostedViews = true }
        // Scale 0.5x around origin + translate (10, 20), drawing a rect placed at (20, 40) in local space.
        // Local (0, 0) of the RenderNode corresponds to rect top-left (20, 40) -> device (20, 40).
        // Local (40, 40) -> rect (60, 80) -> device (40, 60).
        val ops = op1(0.5f, 0f, 0f, 0.5f, 10f, 20f) + op28(7, 20f, 40f, 40f, 40f)
        val drawn = replayNative(ops, node, origins)

        val pt = floatArrayOf(0f, 0f, 40f, 40f)
        drawn.mapPoints(pt)
        assertEquals(20f, pt[0], 1e-3f)
        assertEquals(40f, pt[1], 1e-3f)
        assertEquals(40f, pt[2], 1e-3f)
        assertEquals(60f, pt[3], 1e-3f)

        // PaintedOrigins must also return the live scaled transform (not skip it as a kept route).
        val fromOrigins = Matrix()
        val visible = RectF(0f, 0f, 40f, 40f)
        assertTrue("transformed native view must remain hittable in PaintedOrigins", origins.transform(node, fromOrigins))
        assertTrue(origins.transform(node, fromOrigins, visible))
        val opt = floatArrayOf(0f, 0f, 40f, 40f)
        fromOrigins.mapPoints(opt)
        assertEquals(20f, opt[0], 1e-3f)
        assertEquals(40f, opt[1], 1e-3f)
        assertEquals(40f, opt[2], 1e-3f)
        assertEquals(60f, opt[3], 1e-3f)
    }
}
