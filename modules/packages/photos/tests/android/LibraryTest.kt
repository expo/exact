package exact.modules.exact_photos

import android.Manifest.permission.READ_EXTERNAL_STORAGE
import android.Manifest.permission.READ_MEDIA_IMAGES
import android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED
import android.content.Context
import android.os.Build
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.coroutines.*

data class LibraryPhoto(val id: String, val takenAt: Double?)
data class PhotoLibrary(val photos: List<LibraryPhoto>, val status: String)

private fun <T> await(call: suspend () -> T): Result<T> {
    val future = CompletableFuture<Result<T>>()
    call.startCoroutine(Continuation(EmptyCoroutineContext) { future.complete(it) })
    return future.get(5, TimeUnit.SECONDS)
}

fun library(expect: (Boolean, String) -> Unit) {
    val app = Context()
    val host = ExactModuleContext(app)
    fun query(limit: Long? = null, after: Double? = null, before: Double? = null) =
        await { queryLibrary(host, after, before, limit) }.getOrThrow()
    fun refusal(id: String) = (await { openPhoto(host, id) }.exceptionOrNull() as? ExactCallFailure)?.code
    fun args() = app.contentResolver.asked.values
    try {
        Build.VERSION.SDK_INT = 35
        app.contentResolver.library = listOf(listOf(9L, 2000L), listOf(8L, 1000L), listOf(7L, null))
        expect(query() == PhotoLibrary(emptyList(), "prompt") && args().isEmpty(), "no press")
        host.dialog = {}
        expect(query() == PhotoLibrary(emptyList(), "denied") && args().isEmpty(), "denied")
        expect(refusal("9") == "PermissionDenied", "no access")

        var name = ""
        host.dialog = { name = it; app.allowed.add(READ_MEDIA_VISUAL_USER_SELECTED) }
        expect(query().status == "limited" && name == READ_MEDIA_IMAGES, "limited")
        app.allowed.clear()
        Build.VERSION.SDK_INT = 32
        host.dialog = { name = it; app.allowed.add(it) }
        expect(query().status == "granted" && name == READ_EXTERNAL_STORAGE, "older permission")
        app.allowed.clear()
        Build.VERSION.SDK_INT = 35

        val all = query()
        expect(all.status == "granted" && all.photos.map { it.takenAt } == listOf(2000.0, 1000.0, null), "capture times")
        expect(args()["where"] == "" && args()["order"] == "datetaken DESC, _id DESC" && args()["limit"] == 50, "newest first")
        val some = query(limit = 1, after = 999.5, before = 3000.0)
        expect(args()["where"] == "datetaken >= ? AND datetaken < ?" && args()["args"] == listOf("1000", "3000"), "bounds")
        expect(some.photos.map { it.id } == listOf("9"), "row limit")
        app.contentResolver.library = emptyList()
        expect(query() == PhotoLibrary(emptyList(), "granted"), "empty")

        val opened = await { openPhoto(host, "9") }.getOrThrow()
        val copy = File(app.cacheDir, opened.id.removePrefix("app:/"))
        expect(opened.kind == "image" && runCatching { copy.readText() }.getOrNull() == "content://media/external/images/media/9", "opened")
        for (id in listOf("404", "../9", "content://settings/secure")) expect(refusal(id) == "NotFound", id)
        host.service!!.close()
        expect(!copy.exists(), "library cleanup")
    } finally {
        host.service?.close()
        app.cacheDir.deleteRecursively()
    }
}
