package exact.android

import android.content.Context
import java.io.IOException
import java.net.InetAddress
import java.nio.ByteBuffer

internal const val DATA_ACTOR = true

/** The worker that keeps one app.ts module for a session (LLP 1192 D1). */
internal object DataActorNative {
    @JvmStatic external fun install(
        handle: Long,
        http: AppHttpClient,
        sockets: LibrarySocketsFactory,
        waker: AuthFenceWaker,
        nowMs: Long,
    )

    /** Whether the session took something that the worker posted. */
    @JvmStatic external fun wake(handle: Long, nowMs: Long): Boolean

    /** The addresses that the grants let a WebSocket to [url] dial, each after its length. */
    @JvmStatic external fun addresses(poolCtx: Long, url: String): ByteArray
}

internal fun installDataActor(handle: Long, context: Context, waker: AuthFenceWaker, nowMs: Long) {
    var http = if (APP_UPLOAD) appUploadClient(context) else AppHttpClient { context.flushSettings() }
    if (APP_DOWNLOAD) http = appDownloadClient(context, http)
    DataActorNative.install(handle, http, ActorSockets(), waker, nowMs)
}

internal fun wakeDataActor(handle: Long, nowMs: Long): Boolean = DataActorNative.wake(handle, nowMs)

/** A proxy would look the name up again, so these connections use none. */
private class ActorSockets : LibrarySocketsFactory() {
    override fun open(poolCtx: Long): LibrarySocketsPool = NioLibrarySocketsPool(
        poolCtx,
        LibrarySocketsNative::onEvent,
        LibrarySocketsNative::release,
        proxySelectorProvider = { null },
    )
}

/** [hold] keeps the memory behind [poolCtx] until [release], also when the pool closes meanwhile. */
internal fun actorAddresses(
    poolCtx: Long,
    url: String,
    hold: () -> Boolean,
    release: () -> Unit,
): Array<InetAddress> {
    if (!hold()) throw IOException("The session has ended")
    val found = try {
        DataActorNative.addresses(poolCtx, url)
    } finally {
        release()
    }
    return decodeAddresses(found)
}

internal fun decodeAddresses(found: ByteArray): Array<InetAddress> {
    val bytes = ByteBuffer.wrap(found)
    val addresses = ArrayList<InetAddress>()
    while (bytes.hasRemaining()) {
        addresses.add(InetAddress.getByAddress(ByteArray(bytes.get().toInt()).also(bytes::get)))
    }
    return addresses.toTypedArray()
}

/** For `LibrarySockets.kt`. `LibraryHttp.kt`, which has another, is only in apps of compiled code. */
internal fun copyByteBuffer(buf: ByteBuffer): ByteArray {
    val from = buf.duplicate()
    return ByteArray(from.remaining()).also(from::get)
}
