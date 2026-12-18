@file:Suppress("NOTHING_TO_INLINE")

package exact.android

import android.content.Context
import android.widget.EditText
import java.nio.ByteBuffer

internal const val EXACT_FIELD_SIZING_ENABLED: Boolean = false
typealias GrowingFieldState = ExactPickerHost

/**
 * Zero-class, compile-time-inlined growing-textarea stub compiled into Android APKs that declare
 * no `field-sizing="content"` bindings (`LLP 1245.001`, `P9`). Every entrypoint is `inline`,
 * leaving zero stub classes or references in plain DEX output under both R8 and D8 packaging.
 */
internal inline fun growingFieldStateClear(@Suppress("UNUSED_PARAMETER") scene: SceneState) {}

internal inline fun growingFieldStateRemove(
    @Suppress("UNUSED_PARAMETER") scene: SceneState,
    @Suppress("UNUSED_PARAMETER") id: Int,
) {}

internal inline fun growingFieldStateApplyTail(
    @Suppress("UNUSED_PARAMETER") scene: SceneState,
    @Suppress("UNUSED_PARAMETER") buf: ByteBuffer,
) {}

internal inline fun <T : EditText> createGrowingEditText(
    @Suppress("UNUSED_PARAMETER") context: Context,
    fallback: () -> T,
): T = fallback()

internal inline fun syncGrowingField(
    @Suppress("UNUSED_PARAMETER") scene: SceneState,
    @Suppress("UNUSED_PARAMETER") node: SceneNode,
    @Suppress("UNUSED_PARAMETER") edit: EditText,
    @Suppress("UNUSED_PARAMETER") density: Float,
) {}
