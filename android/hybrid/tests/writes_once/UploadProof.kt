package exact.android

import android.net.http.UploadDataProvider
import android.net.http.UploadDataSink
import java.nio.ByteBuffer

private class UploadResult : UploadDataSink() {
    var final: Boolean? = null
    var rewound = false
    var error: Exception? = null
    override fun onReadSucceeded(finalChunk: Boolean) { final = finalChunk }
    override fun onReadError(exception: Exception) { error = exception }
    override fun onRewindSucceeded() { rewound = true }
    override fun onRewindError(exception: Exception) { error = exception }
}

private fun provider(name: String, vararg args: Any): UploadDataProvider {
    val type = Class.forName("${LibraryHttpPool::class.java.packageName}.$name")
    return type.declaredConstructors.single().apply { isAccessible = true }
        .newInstance(*args) as UploadDataProvider
}

internal fun uploadProofs() {
    val progress: (Long, Long) -> Unit = { _, _ -> }
    for (writes in listOf(false, true)) {
        val length = if (writes) -1L else 0L
        val one = provider("OneShotUploadProvider", ByteArray(0), writes, progress)
        check(one.length == length) { "one-shot empty length: ${one.length}" }
        val oneRead = UploadResult()
        one.read(oneRead, ByteBuffer.allocateDirect(8))
        check(oneRead.final == writes && oneRead.error == null) { "one-shot empty end" }
        val rewind = UploadResult()
        one.rewind(rewind)
        check(if (writes) rewind.error != null else rewind.rewound) { "one-shot write rewind" }
        one.close()
    }
}
