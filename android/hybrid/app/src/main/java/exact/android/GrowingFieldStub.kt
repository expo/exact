@file:Suppress("NOTHING_TO_INLINE")

package exact.android

import android.content.Context
import android.widget.EditText

internal const val EXACT_FIELD_SIZING_ENABLED: Boolean = false

/**
 * Zero-class, compile-time-inlined growing-textarea stub compiled into Android APKs that declare
 * no `field-sizing="content"` bindings (`LLP 1245.001`, `P9`). Every entrypoint is `inline`,
 * leaving zero stub classes or references in plain DEX output under both R8 and D8 packaging.
 */
internal inline fun <T : EditText> createGrowingEditText(
    @Suppress("UNUSED_PARAMETER") context: Context,
    fallback: () -> T,
): T = fallback()

internal inline fun syncGrowingField(
    @Suppress("UNUSED_PARAMETER") node: SceneNode,
    @Suppress("UNUSED_PARAMETER") edit: EditText,
    @Suppress("UNUSED_PARAMETER") density: Float,
) {}

internal inline fun textareaLineLimit(edit: EditText, innerHeight: Int): Int =
    if (innerHeight < 2 * edit.lineHeight) 1 else Int.MAX_VALUE
