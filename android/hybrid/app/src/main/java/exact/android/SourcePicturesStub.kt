@file:Suppress("UNUSED_PARAMETER")

package exact.android.images

import exact.android.HttpReply

internal const val SOURCE_PICTURES = false

internal class SourcePictures {
    fun expect(id: Long): ((HttpReply, (HttpReply) -> Unit) -> Unit)? = null
    fun bytes(url: String): ByteArray? = null
    fun release(id: Long) {}
    fun takeReleased(): List<String> = emptyList()
    fun shutdown() {}
}
