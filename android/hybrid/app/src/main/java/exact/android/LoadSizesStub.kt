@file:Suppress("UNUSED_PARAMETER")
package exact.android.images

// LOAD_SIZES guards each call.
internal const val LOAD_SIZES = false
internal typealias LoadSizes = Any

internal fun LoadSizes.measured(url: String, natural: Any) {}
internal fun LoadSizes.retain(urls: Set<String>) {}
internal fun ImageStore.loadSize(url: String?) = ""
