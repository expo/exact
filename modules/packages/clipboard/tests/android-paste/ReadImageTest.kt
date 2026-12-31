package exact.android

import android.app.Activity
import android.content.ClipData
import android.content.Picture
import android.net.Uri
import android.os.Process
import exact.android.app.Arguments
import exact.android.app.GeneratedLocalCalls
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit.SECONDS
import javax.imageio.ImageIO
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine

internal typealias CommandTargets = Map<Pair<String, String>, Pair<Any, (String, Map<String, Any?>) -> Any?>>

internal interface OwnerGate {
    fun post(block: Runnable): Boolean
}

private const val ID = "local/@exact/clipboard"
private val activity = Activity()
private val session = ExactModuleContext(activity)
private val fixture = File(System.getProperty("fixtures"), "image/assets")
private val png = File(fixture, "badge.png").readBytes()

private class Paste(retire: Boolean = false) {
    lateinit var timeout: Runnable
    val answer = CompletableFuture<Result<ByteArray>>()
    private val lease: ExactModuleContext = ExactModuleContext(
        activity,
        session = session,
        postMainHook = { it() },
        postDelayedHook = { ms, task ->
            check(ms == 1500L)
            timeout = task
            if (retire) close()
        },
        removeCallbacksHook = {},
    )

    fun close() = lease.close()

    init {
        val invoke = suspend {
            GeneratedLocalCalls().invoke(lease, ID, "readImage", byteArrayOf(6, 0, 0, 0, 0)) { _, _, _, _ -> error("view") }
        }
        invoke.startCoroutine(Continuation(EmptyCoroutineContext) { answer.complete(it) })
    }

    fun deliver() {
        checkNotNull(activity.replies.poll(10, SECONDS)) { "Missing worker reply" }.run()
    }

    fun refused(code: String) {
        val error = answer.get(10, SECONDS).exceptionOrNull()
        check((error as? ExactCallFailure)?.code == code) { "Expected $code, got $error" }
        close()
    }
}

private fun picture(name: String) {
    val bytes = File(fixture, name).readBytes()
    activity.contentResolver.open = { Picture(bytes) }
    val call = Paste()
    call.deliver()
    val reply = Arguments(call.answer.get(10, SECONDS).getOrThrow())
    val original = ImageIO.read(bytes.inputStream())
    val path = reply.record(4) {
        check(reply.option { reply.number() } == original.height.toDouble())
        val url = checkNotNull(reply.option { reply.text() })
        check(reply.option { reply.text() } == "image/png")
        check(reply.option { reply.number() } == original.width.toDouble())
        url
    }
    reply.end()
    call.close()
    // A file pick clears copies from other processes before making its own directory.
    val root = File(activity.cacheDir, "tmp/picked")
    val prefix = "${Process.myPid()}-"
    root.listFiles()?.forEach { if (!it.name.startsWith(prefix)) it.deleteRecursively() }
    File(root, prefix + "pick").mkdirs()
    val saved = File(activity.cacheDir, path.removePrefix("app:/"))
    check(saved.isFile) { "A file pick deleted $name" }
    val pasted = ImageIO.read(saved)
    for (x in 0 until original.width) for (y in 0 until original.height) {
        check(pasted.getRGB(x, y) == original.getRGB(x, y)) { "$name at $x,$y" }
    }
}

fun main() {
    check(GeneratedLocalCalls().presentation(ID, "readImage") != null)
    val resolver = activity.contentResolver
    activity.clipboard.clip = ClipData.newUri(resolver, "picture", Uri.parse("content://other/photo.png"))
    activity.focused = false
    val unfocused = Paste()
    check(unfocused.answer.isDone) { "An unfocused call reached the worker" }
    unfocused.refused("PermissionDenied")
    activity.focused = true
    fun refuses(code: String, provider: () -> Picture) {
        resolver.open = provider
        Paste().apply {
            deliver()
            refused(code)
        }
    }
    refuses("PermissionDenied") { throw SecurityException() }
    refuses("INVALID_IMAGE") { Picture("text".toByteArray()) }
    refuses("PAYLOAD_TOO_LARGE") { Picture(png, (64L shl 20) + 1) }
    picture("badge.png")
    picture("photo.jpg")

    resolver.open = { Picture(png) }
    val hidden = Paste()
    activity.focused = false
    hidden.deliver()
    hidden.refused("PermissionDenied")
    activity.focused = true

    val stalled = CompletableFuture<Picture>()
    resolver.open = { stalled.get(10, SECONDS) }
    val slow = Paste()
    activity.focused = false
    slow.timeout.run()
    check(slow.answer.isDone) { "Missing timeout" }
    slow.refused("UNAVAILABLE")
    activity.focused = true
    stalled.complete(Picture(png))
    slow.deliver()

    resolver.open = { Picture(png) }
    Paste(retire = true)
    val late = Paste()
    check(!late.answer.isDone) { "A retired call kept the worker busy" }
    session.close()
    late.deliver()
    check(activity.cacheDir.walk().none { it.isFile }) { "A closed session kept a picture" }
    late.close()
    listOf(activity.cacheDir, activity.filesDir).forEach(File::deleteRecursively)
}
