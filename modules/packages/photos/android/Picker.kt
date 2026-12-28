package exact.modules.exact_photos

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.ext.SdkExtensions
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.io.File
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.FutureTask
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.suspendCoroutine

private fun cancelled() = ExactCallFailure("Cancelled", "No media was selected.")

internal suspend fun pickMedia(context: ExactModuleContext): List<PhotoAsset> {
    val policy = ExactPhotoPickPolicy()
    val app = checkNotNull(context.androidContext)
    val choice = context.present(request(app, policy.boundedMaxCount))
    val data = choice.data
    if (choice.resultCode != Activity.RESULT_OK || data == null) throw cancelled()
    val clip = data.clipData
    val uris = if (clip != null) {
        require(clip.itemCount <= policy.boundedMaxCount) { "Too many items" }
        List(clip.itemCount) { requireNotNull(clip.getItemAt(it).uri) }
    } else {
        listOfNotNull(data.data)
    }
    if (uris.isEmpty()) throw cancelled()
    val session = context.service(PickedFiles::class.java) { PickedFiles() }
    return session.pick(context, app, policy, uris)
}

private fun request(context: Context, limit: Int): Intent {
    if (Build.VERSION.SDK_INT >= 33 ||
        Build.VERSION.SDK_INT >= 30 && SdkExtensions.getExtensionVersion(30) >= 2
    ) {
        val picker = Intent(MediaStore.ACTION_PICK_IMAGES)
        if (picker.resolveActivity(context.packageManager) != null) {
            val count = minOf(limit, MediaStore.getPickImagesMaxLimit())
            if (count > 1) picker.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, count)
            return picker
        }
    }
    // Older galleries can return one MediaStore item. Apply the same URI checks to both paths.
    val gallery = Intent(Intent.ACTION_PICK).setType("*/*")
        .putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/*", "video/*"))
    if (gallery.resolveActivity(context.packageManager) != null) return gallery
    throw ExactCallFailure("Unavailable", "No photo picker or gallery is installed.")
}

/** The host can read app:/tmp URLs. Only the selected files live until the session ends. */
private class PickedFiles : AutoCloseable {
    private val worker = ThreadPoolExecutor(0, 1, 10L, TimeUnit.SECONDS, ArrayBlockingQueue(1))
    private val files = mutableListOf<File>()

    suspend fun pick(
        call: ExactModuleContext,
        context: Context,
        policy: ExactPhotoPickPolicy,
        uris: List<Uri>,
    ): List<PhotoAsset> = suspendCoroutine { reply ->
        val retired = AtomicBoolean()
        val task = object : FutureTask<Result<List<PhotoAsset>>>({
            runCatching { stage(context, policy, uris, retired) }
        }) {
            override fun done() {
                reply.resumeWith(if (isCancelled) Result.failure(cancelled()) else get())
            }
        }
        try {
            worker.execute(task)
        } catch (_: RejectedExecutionException) {
            reply.resumeWith(Result.failure(ExactCallFailure("Unavailable", "Photo staging is busy.")))
            return@suspendCoroutine
        }
        call.onStop {
            retired.set(true)
            worker.remove(task)
            task.cancel(true)
        }
    }

    private fun stage(
        context: Context,
        policy: ExactPhotoPickPolicy,
        uris: List<Uri>,
        retired: AtomicBoolean,
    ): List<PhotoAsset> {
        fun current() = !retired.get() && !worker.isShutdown
        val selection = PhotoSelection(context.contentResolver, policy)
        val folder = File(context.cacheDir, "tmp")
        folder.mkdirs()
        val batch = mutableListOf<File>()
        try {
            val assets = uris.map { uri ->
                check(current()) { "Cancelled" }
                val (mime, kind) = selection.inspect(uri)
                val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "bin"
                val file = File.createTempFile("picked-", ".$ext", folder)
                batch.add(file)
                selection.copyBounded(uri, file, ::current)
                PhotoAsset(id = "app:/tmp/${file.name}", kind = kind)
            }
            synchronized(files) {
                check(current()) { "Cancelled" }
                files.addAll(batch)
            }
            return assets
        } catch (error: Throwable) {
            batch.forEach { it.delete() }
            throw error
        }
    }

    override fun close() {
        worker.shutdownNow().forEach { (it as FutureTask<*>).cancel(false) }
        synchronized(files) {
            files.forEach { it.delete() }
            files.clear()
        }
    }
}
