package exact.android

import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

interface AuthFenceWaker

internal const val ROOT_SETTINGS = false
internal inline fun android.content.Context.flushSettings() {}

object DataActorTest {
    @JvmStatic
    fun main(args: Array<String>) {
        val v4 = byteArrayOf(127, 0, 0, 1)
        val v6 = ByteArray(16).also { it[15] = 1 }
        val ports = listOf(byteArrayOf(0x22, 0x53), byteArrayOf(-1, -1))
        val found = decodeAddresses(byteArrayOf(4) + v4 + ports[0] + byteArrayOf(16) + v6 + ports[1])
        check(found.size == 2)
        check(found[0].address.address.contentEquals(v4) && found[0].port == 8787)
        check(found[1].address.address.contentEquals(v6) && found[1].port == 65535)

        var releases = 0
        fun lookup(held: Boolean) = runCatching {
            actorAddresses(1, "wss://feed.test/", { held }, { releases++ })
        }.exceptionOrNull()

        check(lookup(false) is IOException)
        check(releases == 0)
        // No JNI library is loaded. Even a failed lookup must give the pool back.
        check(lookup(true) is UnsatisfiedLinkError)
        check(releases == 1)
        compiledSocketBesideActor()
    }

    // The compiled library has its own pool and no actor route, even with DataActorNative linked.
    private fun compiledSocketBesideActor() {
        val done = CountDownLatch(1)
        val pool = LibrarySocketsFactory({ _, _, _, _, _, _, _ -> }, { done.countDown() }).open(1)
        try {
            ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { server ->
                server.soTimeout = 5000
                val url = "ws://127.0.0.1:${server.localPort}/compiled".toByteArray()
                val spec = ByteBuffer.allocate(url.size + 12).order(ByteOrder.LITTLE_ENDIAN)
                spec.putInt(url.size).put(url).putInt(0).putInt(0).flip()
                pool.connect(1, spec)
                server.accept().use { peer ->
                    peer.soTimeout = 5000
                    check(peer.getInputStream().bufferedReader().readLine() == "GET /compiled HTTP/1.1")
                }
            }
        } finally {
            pool.close()
            check(done.await(5, TimeUnit.SECONDS))
        }
    }
}
