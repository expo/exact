package exact.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Typeface
import android.text.TextPaint
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE, qualifiers = "en-rUS-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class LanguageTest {
    private val measurer = PlanTextMeasurer(2f, null, null)

    private fun label(language: String) = SceneNode(1).apply {
        kind = KIND_TEXT
        text = "骨"
        fontSize = 40f
        this.language = language
    }

    private fun picture(paint: TextPaint): Bitmap = Bitmap.createBitmap(100, 120, Bitmap.Config.ARGB_8888).also {
        Canvas(it).drawText("骨", 5f, 90f, paint)
    }

    /** A paint that Android alone set up. */
    private fun native(language: String) = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply {
        textSize = 80f
        typeface = Typeface.create(Typeface.SANS_SERIF, 400, false)
        color = Color.BLACK
        if (language.isNotEmpty()) textLocale = Locale.forLanguageTag(language)
    }

    /** The same label is reused, and only its language changes. */
    @Test
    fun aLabelHasTheGlyphsThatAndroidPicksForItsLanguage() {
        val label = label("ja")
        val neighbour = measurer.drawPaintFor(label("ko"), Color.BLACK)
        for (language in listOf("ja", "zh-Hans", "", "ja")) {
            label.language = language
            val drawn = picture(measurer.drawPaintFor(label, Color.BLACK))
            assertTrue(language, drawn.sameAs(picture(native(language))))
        }
        assertFalse("the two languages share a glyph", picture(native("ja")).sameAs(picture(native("zh-Hans"))))
        assertEquals("ko", neighbour.textLocale.toLanguageTag())
        label.reset(2)
        assertEquals("", label.language)
    }

    @Test
    fun runsOfAParagraphKeepTheirOwnLanguages() {
        val scene = SceneState()
        val paragraph = SceneNode(1).apply { kind = KIND_TEXT; fontSize = 40f; children = intArrayOf(2, 3) }
        for ((id, language) in listOf(2 to "ja", 3 to "zh-Hans")) {
            scene.nodes[id] = label(language).apply { reset(id); kind = KIND_TEXT; text = "骨"; fontSize = 40f; this.language = language }
        }
        val primitives = CanvasPrimitives(2f, measurer, ExactVectorRenderer(RuntimeEnvironment.getApplication().assets), ExactThemeState())
        val drawn = Bitmap.createBitmap(200, 120, Bitmap.Config.ARGB_8888)
        primitives.drawParagraph(Canvas(drawn), scene, paragraph, 200f, Color.BLACK)
        val baseline = checkNotNull(paragraph.cachedLayout).getLineBaseline(0).toFloat()
        val expected = Bitmap.createBitmap(200, 120, Bitmap.Config.ARGB_8888)
        Canvas(expected).apply {
            drawText("骨", 0f, baseline, native("ja"))
            drawText("骨", native("ja").measureText("骨"), baseline, native("zh-Hans"))
        }
        assertTrue(drawn.sameAs(expected))
    }

    /** The lines of Thai and Japanese text break where Android breaks them in the measured language. */
    @Test
    fun aTextIsMeasuredInItsLanguage() {
        fun bytes(language: String) = language.toByteArray().copyOf(11)
        fun size(runs: ByteArray?): Pair<Float, Float> = FloatArray(3).also {
            measurer.measureRuns("骨と骨", 40f, 400, 0, false, 0f, 0f, false, Float.POSITIVE_INFINITY, 0, it, runs)
        }.let { it[0] to it[1] }
        for (language in listOf("ja", "zh-Hans", "ja")) {
            val run = ByteBuffer.allocate(29).order(ByteOrder.LITTLE_ENDIAN).putInt(3).putFloat(40f)
                .putShort(400).putShort(0).put(0).put(0).putFloat(0f).put(bytes(language))
            val width = kotlin.math.ceil(native(language).measureText("骨と骨")) / 2f
            assertEquals(language, width, size(bytes(language)).first, 0f)
            assertEquals(language, width, size(run.array()).first, 0f)
            assertEquals(language, measurer.paintFor(40f, 400, 0, false, false, 0f, language).textLocale.toLanguageTag())
        }
        assertEquals(Locale.getDefault(), measurer.paintFor(40f, 400, 0, false, false, 0f).textLocale)
    }
}
