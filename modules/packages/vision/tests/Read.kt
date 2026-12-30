package exact.android

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import exact.modules.exact_vision.detectFaces
import java.io.File
import java.util.concurrent.CancellationException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine
import kotlin.math.abs

// Run off main with the visitor fixture's generated bindings. Put wall.png and the public
// domain 512 px portrait from https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut
// in files/data as wall.png and portrait.png.
internal suspend fun readFaces(app: android.content.Context) {
    val folder = File(app.filesDir, "data")
    val source = BitmapFactory.decodeFile(File(folder, "portrait.png").path)
    val turned = Bitmap.createBitmap(source, 0, 0, 512, 512, Matrix().apply { setRotate(-90f) }, false)
    val file = File(folder, "turned.jpg")
    file.outputStream().use { turned.compress(Bitmap.CompressFormat.JPEG, 98, it) }
    ExifInterface(file.path).apply {
        setAttribute(ExifInterface.TAG_ORIENTATION, "6")
        saveAttributes()
    }
    val context = ExactModuleContext(app)
    suspend fun read(name: String, limit: Long? = null) = detectFaces(context, "app:/data/$name", limit)
    try {
        val front = read("portrait.png")
        val rotated = read("turned.jpg")
        for (page in listOf(front, rotated)) {
            check(page.width == 512.0 && page.height == 512.0)
            val face = page.faces.single()
            val box = face.boundingBox
            // Vision on macOS measures 171,72 104x104. ML Kit includes more forehead.
            check(abs(box.x - 171) < 30 && abs(box.y - 72) < 30)
            check(abs(box.width - 104) < 30 && abs(box.height - 104) < 30)
            check(face.landmarks.map { it.type }.sorted() == listOf("eye", "eye", "mouth", "nose"))
            check(face.landmarks.flatMap { it.locations }.all { it.x in 150.0..300.0 && it.y in 55.0..190.0 })
            check(face.android?.leftEyeOpenProbability != null && face.android.rightEyeOpenProbability != null)
            check(face.faceCaptureQuality == null)
        }
        val wall = read("wall.png")
        check(wall.width == 4096.0 && wall.height == 512.0 && wall.faces.isEmpty())
        val other = ExactModuleContext(app)
        val cancelled = CompletableFuture<Boolean>()
        val pending: suspend () -> Unit = { detectFaces(other, "app:/data/wall.png", null) }
        pending.startCoroutine(object : Continuation<Unit> {
            override val context = EmptyCoroutineContext
            override fun resumeWith(result: Result<Unit>) {
                cancelled.complete(result.exceptionOrNull() is CancellationException)
            }
        })
        other.retire()
        check(cancelled.get(30, TimeUnit.SECONDS))
        check(read("portrait.png", 1).faces.size == 1)
    } finally {
        context.retire()
    }
}
