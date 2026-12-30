package exact.android

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.ColorSpace
import exact.android.images.ImageStore
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.ByteArrayOutputStream
import java.util.Base64
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/** The uniform renderer has the pixels of each picture in sRGB (LLP 1172.023.007 D16). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], manifest = Config.NONE, qualifiers = "mdpi")
class PictureColoursTest {
    private val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
    private val transport = HttpTransport({ error("No HTTP") }, false)

    private fun shown(space: ColorSpace.Named): Int {
        val picture = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888, false, ColorSpace.get(space))
        picture.eraseColor(COLOUR)
        val file = ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        val url = "data:image/png;base64," + Base64.getEncoder().encodeToString(file)
        val ready = LinkedBlockingQueue<Unit>()
        val store = ImageStore(activity, activity.assets, transport, { it }) { ready.add(Unit) }
        try {
            store.getOrFetch(url, SIDE, SIDE)
            ready.poll(10, TimeUnit.SECONDS)
            store.drainReadyUrls(ArrayList())
            val bitmap = store.getOrFetch(url, SIDE, SIDE)!!
            assertEquals(ColorSpace.get(ColorSpace.Named.SRGB), bitmap.colorSpace)
            return bitmap.getPixel(SIDE / 2, SIDE / 2)
        } finally {
            store.shutdown()
        }
    }

    @Test fun aPictureWithOtherColoursIsConverted() {
        for (space in listOf(ColorSpace.Named.SRGB, ColorSpace.Named.DISPLAY_P3, ColorSpace.Named.ADOBE_RGB)) {
            val pixel = shown(space)
            for (part in listOf(Color::red, Color::green, Color::blue)) assertEquals("$space", part(COLOUR), part(pixel), 2)
        }
        transport.shutdown()
    }

    private fun assertEquals(of: String, expected: Int, actual: Int, within: Int) =
        assertEquals(of, expected.toDouble(), actual.toDouble(), within.toDouble())

    private companion object {
        const val SIDE = 40
        const val COLOUR = 0xFF3E827F.toInt()
    }
}
