package exact.android

import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputConnectionWrapper
import android.view.inputmethod.TextAttribute

internal const val FIELD_COMPOSITION = true
private const val COMPLETION_BIT = 1 shl 21

internal object CompositionNative {
    @JvmStatic external fun finish(
        handle: Long, revision: Long, node: Int, generation: Int,
        value: String, data: String, secure: Boolean, nowMs: Long,
    ): Boolean
}

internal open class CompositionHost : FieldCommandHost() {
    var onCompletion: ((Long, Int, Int, String, String, Boolean) -> Unit)? = null
}

internal fun ExactFieldHost.bindCompletions(
    post: (Runnable) -> Boolean, session: () -> Long, now: () -> Long, drain: () -> Unit,
) {
    onCompletion = { revision, id, generation, value, data, secure ->
        post(Runnable {
            val h = session()
            if (h != 0L) {
                CompositionNative.finish(h, revision, id, generation, value, data, secure, now())
                drain()
            }
        })
    }
}

internal open class CompositionBinding : CaretBinding() {
    var prefix = -1
    var suffix = 0
    var segment: String? = null
    var secureMark = false
    val hasMark get() = prefix >= 0

    fun resetComposition() {
        prefix = -1
        segment = null
        secureMark = false
    }
}

// Connections share the editable. Remember its surrounding text lengths while
// marked, then keep the committed segment through any later edits in the batch.
internal fun ExactFieldHost.FieldBinding.sampleComposition() {
    if (suppressWatch || fieldHints and COMPLETION_BIT == 0) return
    val text = view.text ?: return
    val start = BaseInputConnection.getComposingSpanStart(text)
    val end = BaseInputConnection.getComposingSpanEnd(text)
    if (start >= 0 && end > start) {
        prefix = start
        suffix = text.length - end
        secureMark = secureMark || isSecure
        segment = null
    } else if (hasMark && segment == null) {
        val last = text.length - suffix
        segment = if (prefix < last) text.substring(prefix, last) else ""
    }
}

internal fun ExactFieldHost.finishComposition(binding: ExactFieldHost.FieldBinding) {
    val data = binding.segment ?: return
    val secure = binding.isSecure || binding.secureMark
    binding.resetComposition()
    val target = scene.nodes[binding.id] ?: return
    if (target.generation != binding.generation || target.inert || target.isDisabled ||
        target.isReadonlyField || binding.fieldHints and COMPLETION_BIT == 0
    ) return
    onCompletion?.invoke(scene.revision, binding.id, binding.generation, binding.view.text.toString(), data, secure)
}

// Android forwards these overloads directly to the target, bypassing
// the two-argument overrides even when the IME passes a null attribute.
internal fun InputConnection.observeAttributes(changed: () -> Unit): InputConnection =
    object : InputConnectionWrapper(this, false) {
        override fun commitText(text: CharSequence, position: Int, attr: TextAttribute?) =
            super.commitText(text, position, attr).also { changed() }
        override fun setComposingText(text: CharSequence, position: Int, attr: TextAttribute?) =
            super.setComposingText(text, position, attr).also { changed() }
        override fun setComposingRegion(start: Int, end: Int, attr: TextAttribute?) =
            super.setComposingRegion(start, end, attr).also { changed() }
    }
