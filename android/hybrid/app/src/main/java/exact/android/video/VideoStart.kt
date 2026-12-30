package exact.android

import android.content.Context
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

/** Android starts at the bandwidth listed first, then measures the connection itself. */
internal fun startVideo(
    context: Context, url: String, width: Int, height: Int, fit: Int, ready: (String) -> Unit,
) {
    val source = android.net.Uri.parse(url).normalizeScheme().toString()
    val uri = runCatching { URI(source) }.getOrNull()
    if (uri == null || uri.scheme !in listOf("https", "http") || uri.host == null ||
        uri.userInfo != null || !uri.path.endsWith(".m3u8", true) || width <= 0 || height <= 0
    ) return ready(source)

    val main = Handler(Looper.getMainLooper())
    thread(name = "HLS start") {
        val master = try {
            val network = context.getSystemService(ConnectivityManager::class.java)
            firstVariant(uri, width, height, fit) { network == null || network.isActiveNetworkMetered }
        } catch (_: Exception) {
            null
        }
        if (master == null) main.post { ready(source) }
        else serveMaster(master, source) { url -> main.post { ready(url) } }
    }
}

private class Variant(val pixels: Long, val fits: Boolean, val lines: String)

internal fun firstVariant(uri: URI, width: Int, height: Int, fit: Int, metered: () -> Boolean): String? {
    if (metered()) return null
    val deadline = System.nanoTime() + 2_000_000_000L
    val request = uri.toURL().openConnection() as HttpURLConnection
    val text = try {
        request.connectTimeout = 2000
        request.readTimeout = 2000
        request.instanceFollowRedirects = false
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
        request.disconnect()
    }
    if (metered()) return null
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
        if (!url.scheme.equals(uri.scheme, ignoreCase = true) || url.rawAuthority != uri.rawAuthority) return null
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
internal fun serveMaster(master: String, original: String, ready: (String) -> Unit) {
    val server = try {
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
    } catch (_: Exception) {
        return ready(original)
    }
    server.use {
        val path = "/${UUID.randomUUID()}.m3u8"
        ready("http://127.0.0.1:${server.localPort}$path")
        try {
            server.soTimeout = 5000
            server.accept().use { client ->
                client.soTimeout = 1000
                val input = client.getInputStream().buffered()
                val deadline = System.nanoTime() + 1_000_000_000L
                val request = StringBuilder()
                while (request.length < 8192 && !request.endsWith("\r\n\r\n")) {
                    if (System.nanoTime() > deadline) return
                    val byte = input.read()
                    if (byte < 0) return
                    request.append(byte.toChar())
                }
                if (!request.startsWith("GET $path HTTP/")) return
                val bytes = master.toByteArray()
                val headers = "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\n" +
                    "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
                client.getOutputStream().apply {
                    write(headers.toByteArray())
                    write(bytes)
                }
            }
        } catch (_: java.io.IOException) {
            // A player released before preparation may never ask for its master.
        }
    }
}
