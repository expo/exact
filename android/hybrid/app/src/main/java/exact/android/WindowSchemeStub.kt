@file:Suppress("UNUSED_PARAMETER")
package exact.android

internal const val VIEWPORT_SCHEME = false
typealias WindowScheme = Any

internal fun ExactThemeState.observeScheme(dark: Boolean) = false
internal val ExactThemeState.pending get() = false
internal fun ExactThemeState.startScheme(dark: Boolean) {}
internal fun ExactThemeState.requestScheme(dark: Boolean, paletteChanged: Boolean) = false
internal fun ExactThemeState.commitScheme(handle: Long, nowMs: Long) {}
internal fun ExactThemeState.takeScheme(ready: Boolean): Boolean? = null
