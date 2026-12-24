@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.view.inputmethod.InputConnection

internal const val FIELD_COMPOSITION = false
internal typealias CompositionHost = FieldCommandHost
internal typealias CompositionBinding = CaretBinding

internal fun ExactFieldHost.bindCompletions(post: (Runnable) -> Boolean, session: () -> Long, now: () -> Long, drain: () -> Unit) {}
internal fun ExactFieldHost.FieldBinding.sampleComposition() {}
internal fun ExactFieldHost.FieldBinding.resetComposition() {}
internal val ExactFieldHost.FieldBinding.hasMark: Boolean get() = false
internal fun ExactFieldHost.finishComposition(binding: ExactFieldHost.FieldBinding) {}
internal fun InputConnection.observeAttributes(changed: () -> Unit) = this
