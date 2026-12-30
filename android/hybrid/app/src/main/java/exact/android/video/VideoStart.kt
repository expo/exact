package exact.android

import android.content.Context
import android.media.MediaPlayer
import android.net.ConnectivityManager
import android.os.Handler
import android.os.Looper
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.URI
import java.util.UUID
import kotlin.concurrent.thread

internal const val VIDEO_START = true

internal fun startPlayer(): MediaPlayer = StartPlayer()

internal class StartPlayer : MediaPlayer() {
    private var cancel: (() -> Unit)? = null
    private var retired = false

    @Synchronized fun track(close: (() -> Unit)?): Boolean {
        if (retired) return false
        cancel = close
        return true
    }

    override fun release() {
        val close = synchronized(this) {
            retired = true
            cancel.also { cancel = null }
        }
        try {
            close?.invoke()
        } finally {
            super.release()
        }
    }
}

/** Android starts at the bandwidth listed first, then measures the connection itself. */
internal fun MediaPlayer.startVideo(
    context: Context, url: String, width: Int, height: Int, fit: Int, ready: (String) -> Unit,
) {
    val source = android.net.Uri.parse(url).normalizeScheme().toString()
    val uri = runCatching { URI(source) }.getOrNull()
    if (uri == null || uri.scheme !in listOf("https", "http") || uri.host == null ||
        uri.userInfo != null || !uri.path.endsWith(".m3u8", true) || width <= 0 || height <= 0
    ) return ready(source)

    val player = this as StartPlayer
    val main = Handler(Looper.getMainLooper())
    thread(name = "HLS start") {
        val master = try {
            val network = context.getSystemService(ConnectivityManager::class.java)
            player.firstVariant(uri, width, height, fit) { network == null || network.isActiveNetworkMetered }
        } catch (_: Exception) {
            null
        }
        if (master == null) main.post { ready(source) }
        else player.serveMaster(master, source) { url -> main.post { ready(url) } }
    }
}

private class Variant(val pixels: Long, val fits: Boolean, val lines: String)

internal fun StartPlayer.firstVariant(uri: URI, width: Int, height: Int, fit: Int, metered: () -> Boolean): String? {
    if (metered()) return null
    val deadline = System.nanoTime() + 2_000_000_000L
    val request = uri.toURL().openConnection() as HttpURLConnection
    val text = try {
        request.connectTimeout = 2000
        request.readTimeout = 2000
        request.instanceFollowRedirects = false
        if (!track(request::disconnect)) return null
        if (request.responseCode != 200) return null
        request.inputStream.use { input ->
            val bytes = ByteArray(128 * 1024 + 1)
            var size = 0
            while (size < bytes.size) {
                if (System.nanoTime() > deadline) return null
                val count = input.read(bytes, size, bytes.size - size)
                if (count < 0) break
                size += count
            }
            if (size == bytes.size) return null
            String(bytes, 0, size, Charsets.UTF_8)
        }
    } finally {
        track(null)
        request.disconnect()
    }
    if (metered()) return null
    return orderMaster(uri, text, width, height, fit)
}

private fun URI.effectivePort() = if (port >= 0) port else if (scheme.equals("https", true)) 443 else 80

internal fun orderMaster(uri: URI, text: String, width: Int, height: Int, fit: Int): String? {
    val lines = text.lineSequence().filter { it.isNotBlank() }.iterator()
    if (!lines.hasNext() || lines.next() != "#EXTM3U") return null
    val header = StringBuilder("#EXTM3U\n")
    val variants = mutableListOf<Variant>()
    val resolution = Regex("""(?:^|,)RESOLUTION=(\d+)x(\d+)(?:,|$)""")
    while (lines.hasNext()) {
        val tag = lines.next()
        if (tag.startsWith("#EXT-X-VERSION:") || tag == "#EXT-X-INDEPENDENT-SEGMENTS") {
            header.appendLine(tag)
            continue
        }
        if (!tag.startsWith("#EXT-X-STREAM-INF:") || variants.size == 8 || !lines.hasNext()) return null
        val size = resolution.find(tag.substringAfter(':')) ?: return null
        val w = size.groupValues[1].toIntOrNull() ?: return null
        val h = size.groupValues[2].toIntOrNull() ?: return null
        val path = lines.next()
        if (w <= 0 || h <= 0 || path.startsWith('#')) return null
        val url = uri.resolve(path)
        if (url.userInfo != null || !url.scheme.equals(uri.scheme, true) ||
            !url.host.equals(uri.host, true) || url.effectivePort() != uri.effectivePort()
        ) return null
        val fits = if (fit == 3) w <= width || h <= height else w <= width && h <= height
        val link = url.toString().replaceBefore(':', uri.scheme)
        variants.add(Variant(w.toLong() * h, fits, "$tag\n$link\n"))
    }
    val best = variants.filter { it.fits }.maxByOrNull { it.pixels } ?: variants.minByOrNull { it.pixels }
    if (best == null || best === variants.first()) return null
    header.append(best.lines)
    for (variant in variants) if (variant !== best) header.append(variant.lines)
    return header.toString()
}

/** MediaPlayer needs an HTTP URL for HLS. Only the master passes through this one-use socket. */
internal fun StartPlayer.serveMaster(master: String, original: String, ready: (String) -> Unit) {
    val server = try {
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
    } catch (_: Exception) {
        return ready(original)
    }
    server.use {
        val path = "/${UUID.randomUUID()}.m3u8"
        try {
            val bytes = master.toByteArray()
            val deadline = System.nanoTime() + 5_000_000_000L
            if (!track(server::close)) return
            ready("http://127.0.0.1:${server.localPort}$path")
            while (true) {
                val left = deadline - System.nanoTime()
                if (left <= 0) return
                server.soTimeout = (left / 1_000_000).toInt().coerceAtLeast(1)
                server.accept().use { client ->
                    if (!track(client::close)) return
                    if (!client.probe(path, bytes)) return
                }
                if (!track(server::close)) return
            }
        } catch (_: java.io.IOException) {
            // Releasing the player closes the socket even while accept or read is blocked.
        } finally {
            track(null)
        }
    }
}

/** Only a HEAD probe leaves the master available for a subsequent GET. */
private fun java.net.Socket.probe(path: String, bytes: ByteArray): Boolean {
    soTimeout = 1000
    val input = getInputStream().buffered()
    val deadline = System.nanoTime() + 1_000_000_000L
    val request = StringBuilder()
    while (!request.endsWith("\r\n\r\n")) {
        if (request.length >= 8192 || System.nanoTime() > deadline) return false
        val byte = input.read()
        if (byte < 0) return false
        request.append(byte.toChar())
    }
    val head = request.startsWith("HEAD $path HTTP/")
    if (!head && !request.startsWith("GET $path HTTP/")) return false
    val headers = "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\n" +
        "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
    getOutputStream().apply {
        write(headers.toByteArray())
        if (!head) write(bytes)
    }
    return head
}
