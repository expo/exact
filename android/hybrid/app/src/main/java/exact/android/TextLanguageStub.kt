@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.icu.text.BreakIterator
import android.text.TextPaint
import java.nio.ByteBuffer

internal const val TEXT_LANGUAGE = false
typealias LanguageNode = ContextNode
typealias LanguageMeasurer = Any

internal var SceneNode.language: String
    get() = ""
    set(_) {}

internal fun SceneNode.readLanguage(buf: ByteBuffer, scene: SceneState) {}
internal fun TextMeasurer.speak(paint: TextPaint) {}
internal fun TextMeasurer.inLanguage(tag: String): TextMeasurer = this
internal fun TextMeasurer.breakAfter(text: CharSequence, paint: TextPaint, from: Int): Int = BreakIterator.DONE
