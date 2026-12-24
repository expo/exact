@file:Suppress("UNUSED_PARAMETER")
package exact.android

internal const val VIEWPORT_SCHEME = false
typealias WindowScheme = Any

internal val ExactThemeState.pending get() = false
internal fun ExactThemeState.startScheme(dark: Boolean) {}
internal fun ExactThemeState.requestScheme(dark: Boolean, paletteChanged: Boolean) = false
internal fun ExactThemeState.commitScheme(accept: (Boolean) -> Boolean) {}
internal fun ExactThemeState.takeScheme(ready: Boolean): Boolean? = null
