package exact.android

import android.icu.text.BreakIterator
import android.text.Spanned
import android.text.TextPaint
import java.nio.ByteBuffer
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

internal const val TEXT_LANGUAGE = true

open class LanguageNode : AtomNode() {
    /** The tag of the nearest `lang`, or an empty string for the system's choice. */
    var language: String = ""
}

/** Read what follows the style of a text. Bit 5 of the alignment announces it. */
internal fun SceneNode.readLanguage(buf: ByteBuffer, scene: SceneState) {
    language = if (textAlign and 0x20 != 0) scene.readUtf8(buf) else ""
    textAlign = textAlign and 0x1F
}

/** Gives the texts of each language a measurer, whose paints have the locale of that language. */
abstract class LanguageMeasurer {
    private var locale: Locale? = null
    private var breaks = HashMap<Locale, Breaks>()

    // The owner thread measures and the UI thread draws.
    private val languages = ConcurrentHashMap<String, TextMeasurer>()

    private class Breaks(locale: Locale) {
        val iterator: BreakIterator = BreakIterator.getLineInstance(locale)
        var text: CharSequence? = null
    }

    internal fun speak(paint: TextPaint) {
        locale?.let { paint.textLocale = it }
    }

    internal fun inLanguage(tag: String): TextMeasurer {
        val own = this as TextMeasurer
        if (tag.isEmpty() || locale != null) return own
        return languages.getOrPut(tag) {
            TextMeasurer(own.density, own.fonts, own.tier2Shaper).also {
                (it as LanguageMeasurer).locale = Locale.forLanguageTag(tag)
                (it as LanguageMeasurer).breaks = breaks
            }
        }
    }

    /**
     * Where [text] may break next after [from], or [BreakIterator.DONE]. As in StaticLayout, the
     * language of each run decides about the breaks inside the run and at its end.
     */
    internal fun breakAfter(text: CharSequence, paint: TextPaint, from: Int): Int {
        var at = from
        while (at < text.length) {
            val run = (text as? Spanned)?.getSpans(at, at + 1, InlineStyle::class.java)?.firstOrNull()
            val end = (text as? Spanned)?.nextSpanTransition(at, text.length, InlineStyle::class.java) ?: text.length
            val locale = (run?.style ?: paint).textLocale
            val rules = breaks.getOrPut(locale) { Breaks(locale) }
            if (rules.text !== text) {
                rules.iterator.setText(text)
                rules.text = text
            }
            val next = rules.iterator.following(at)
            if (next != BreakIterator.DONE && next <= end) return next
            at = end
        }
        return BreakIterator.DONE
    }
}
