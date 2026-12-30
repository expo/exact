package exact.android

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import exact.modules.exact_vision.FaceReader
import exact.modules.exact_vision.canReadPicture
import exact.modules.exact_vision.eyeProbability
import exact.modules.exact_vision.faceMeasurement
import exact.modules.exact_vision.detectFaces
import java.io.File
import java.util.concurrent.CancellationException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine
import kotlin.math.abs

// Run off main with the visitor fixture's generated bindings. Put wall.png, oversize.png
// (a blank 16000×9000 one-bit PNG) and the public-domain 512 px portrait in files/data.
// Save https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut as portrait.png.
internal suspend fun readFaces(app: android.content.Context) {
    val path = "app:/data/portrait.png"
    check(canReadPicture(path, listOf(path)))
    check(canReadPicture(path, listOf("app:")))
    check(!canReadPicture(path, listOf("app:/data/portrait")))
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
        suspend fun refused(name: String, code: String, limit: Long? = null) {
            val error = runCatching { read(name, limit) }.exceptionOrNull()
            check(error is ExactCallFailure && error.code == code) { "$name expected $code, got $error" }
        }
        File(folder, "broken.png").writeText("not an image")
        refused("../portrait.png", "NotAllowedError")
        refused("absent.png", "NotFoundError")
        refused("broken.png", "InvalidStateError")
        refused("portrait.png", "invalidArgument", 0)
        refused("portrait.png", "invalidArgument", -1)
        val session = ExactModuleContext(app)
        val call = ExactModuleContext(app, session = session)
        session.close()
        val stopped = runCatching { detectFaces(call, path, null) }.exceptionOrNull()
        check(stopped is CancellationException) { "Closed session returned $stopped" }
        val closed = FaceReader()
        closed.close()
        check(runCatching { closed.read(context, path, 1) }.exceptionOrNull() is CancellationException)
        for (value in listOf(Float.NaN, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY)) {
            check(eyeProbability(value) == null)
            check(runCatching { faceMeasurement(value) }.exceptionOrNull() is IllegalArgumentException)
        }
        refused("oversize.png", "InvalidStateError")
        val padded = File(folder, "padded.png")
        File(folder, "portrait.png").copyTo(padded, overwrite = true)
        java.io.RandomAccessFile(padded, "rw").use {
            val limit = 50L shl 20
            it.setLength(limit)
            check(read(padded.name).faces.size == 1)
            it.setLength(limit + 1)
            refused(padded.name, "InvalidStateError")
            it.setLength(0)
            refused(padded.name, "InvalidStateError")
        }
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
        suspend fun transformed(bitmap: Bitmap): exact.modules.exact_vision.DetectedFace {
            File(folder, "pose.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
            return read("pose.png").faces.single()
        }
        val edge = transformed(Bitmap.createBitmap(source, 0, 0, 512, 135)).boundingBox
        check(edge.y + edge.height > 145)
        suspend fun pose(x: Float, y: Float, degrees: Float) = transformed(
            Bitmap.createBitmap(source, 0, 0, 512, 512, Matrix().apply {
                setSkew(x, y)
                postRotate(degrees)
            }, true)
        ).pose
        // Vision on the same PNGs reports yaw -12 and +14, pitch -10 on both,
        // and roll +30 and -25 on the two tilted pictures.
        val left = pose(.38f, .15f, 15f)
        val right = pose(-.38f, -.15f, -15f)
        check(left.yaw < -5 && right.yaw > 5)
        check(left.pitch < -5 && right.pitch < -5)
        check(pose(-.38f, .15f, 15f).roll > 20)
        check(pose(.38f, -.15f, -15f).roll < -20)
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
