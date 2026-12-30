package exact.modules.exact_vision

import android.content.res.AssetFileDescriptor
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.SharedMemory
import android.system.Os
import android.system.OsConstants
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.face.Face
import com.google.mlkit.vision.face.FaceDetection
import com.google.mlkit.vision.face.FaceDetectorOptions
import com.google.mlkit.vision.face.FaceLandmark as Mark
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.io.File
import java.util.concurrent.CancellationException
import java.util.concurrent.FutureTask
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import kotlin.coroutines.suspendCoroutine
import kotlin.math.roundToInt

internal fun faceMeasurement(value: Float): Double {
    require(value.isFinite())
    return value.toDouble()
}

internal fun eyeProbability(value: Float?) = value?.takeIf { it.isFinite() }?.toDouble()

private class Picture(val bitmap: Bitmap, val width: Double, val height: Double) {
    private val sx = width / bitmap.width
    private val sy = height / bitmap.height

    fun shape(face: Face): DetectedFace {
        val box = face.boundingBox
        val landmarks = mutableListOf<FaceLandmark>()
        fun mark(type: String, vararg ids: Int) {
            val points = ids.asList().mapNotNull { id ->
                face.getLandmark(id)?.position?.let {
                    VisionPoint(faceMeasurement(it.x) * sx, faceMeasurement(it.y) * sy)
                }
            }
            if (points.isNotEmpty()) landmarks.add(FaceLandmark(type, points))
        }
        mark("eye", Mark.LEFT_EYE)
        mark("eye", Mark.RIGHT_EYE)
        mark("mouth", Mark.MOUTH_LEFT, Mark.MOUTH_BOTTOM, Mark.MOUTH_RIGHT)
        mark("nose", Mark.NOSE_BASE)
        return DetectedFace(
            boundingBox = VisionBox(box.left * sx, box.top * sy, box.width() * sx, box.height() * sy),
            landmarks = landmarks,
            pose = FacePose(
                yaw = faceMeasurement(face.headEulerAngleY),
                pitch = faceMeasurement(face.headEulerAngleX),
                roll = -faceMeasurement(face.headEulerAngleZ),
            ),
            faceCaptureQuality = null,
            android = AndroidDetectedFace(
                eyeProbability(face.leftEyeOpenProbability), eyeProbability(face.rightEyeOpenProbability),
            ),
        )
    }
}

private fun invalid() = ExactCallFailure("InvalidStateError", "Choose a decodable picture up to 50 MiB and 128 megapixels.")

private fun ExactModuleContext.active() = androidContext ?: throw CancellationException()

internal fun canReadPicture(image: String, grants: List<String>) =
    ".." !in image.split('/') && grants.any { image == it || image.startsWith("$it/") }

// Keep the size check and the decode on the same open file.
private fun decode(file: File, header: ImageDecoder.OnHeaderDecodedListener): Bitmap {
    val fd = Os.open(file.path, OsConstants.O_RDONLY or OsConstants.O_NOFOLLOW, 0)
    try {
        val size = Os.fstat(fd).st_size
        if (size !in 1L..(50L shl 20)) throw invalid()
        if (Build.VERSION.SDK_INT >= 31) {
            val source = ImageDecoder.createSource {
                AssetFileDescriptor(ParcelFileDescriptor.dup(fd), 0, size)
            }
            return ImageDecoder.decodeBitmap(source, header)
        }
        // A 50 MiB snapshot can exceed the app heap on Android 10 and 11.
        SharedMemory.create("picture", size.toInt()).use { memory ->
            val bytes = memory.mapReadWrite()
            try {
                while (bytes.hasRemaining()) {
                    if (Os.read(fd, bytes) <= 0) throw invalid()
                }
                bytes.flip()
                return ImageDecoder.decodeBitmap(ImageDecoder.createSource(bytes), header)
            } finally {
                SharedMemory.unmap(bytes)
            }
        }
    } finally {
        Os.close(fd)
    }
}

private fun ExactModuleContext.picture(image: String): Picture {
    val app = active()
    if (!canReadPicture(image, readable)) {
        throw ExactCallFailure("NotAllowedError", "Grant fs.read for this picture or its folder.")
    }
    val file = AppFiles.forApp(app.filesDir, app.cacheDir).path(image)?.toFile()
        ?: throw ExactCallFailure("NotFoundError", "Choose a picture that still exists.")
    var width = 0
    var height = 0
    val bitmap = try {
        decode(file) { decoder, info, _ ->
            // ImageDecoder applies EXIF. Report the same upright space as Vision, but let
            // ML Kit work on at most 2048 pixels per side, even for a full camera still.
            val size = info.size
            if (size.width.toLong() * size.height !in 1L..128_000_000L) throw invalid()
            val side = maxOf(size.width, size.height)
            fun scaled(value: Int, limit: Int) =
                (value * minOf(1.0, limit.toDouble() / side)).roundToInt().coerceAtLeast(1)
            width = scaled(size.width, 4096)
            height = scaled(size.height, 4096)
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.setTargetSize(scaled(size.width, 2048), scaled(size.height, 2048))
        }
    } catch (_: Exception) {
        throw invalid()
    }
    return Picture(bitmap, width.toDouble(), height.toDouble())
}

internal suspend fun detectFaces(context: ExactModuleContext, image: String, maxDetectedFaces: Long?): DetectedFaces {
    if (maxDetectedFaces != null && maxDetectedFaces < 1) {
        throw ExactCallFailure("invalidArgument", "Ask for at least one face.")
    }
    context.active()
    val reader = try {
        context.service(FaceReader::class.java) { FaceReader() }
    } catch (_: IllegalStateException) {
        // The session can close before its individual calls retire.
        throw CancellationException()
    }
    return reader.read(context, image, maxDetectedFaces ?: Long.MAX_VALUE)
}

// Serialize large decodes without holding up the session's other module calls.
internal class FaceReader : AutoCloseable {
    private val worker = ThreadPoolExecutor(0, 1, 10, TimeUnit.SECONDS, ArrayBlockingQueue(16))

    suspend fun read(context: ExactModuleContext, image: String, limit: Long): DetectedFaces =
        suspendCoroutine { reply ->
            val task = object : FutureTask<Result<DetectedFaces>>({
                runCatching { detect(context, image, limit) }
            }) {
                override fun done() {
                    reply.resumeWith(if (isCancelled) Result.failure(CancellationException()) else get())
                }
            }
            try {
                worker.execute(task)
            } catch (_: RejectedExecutionException) {
                if (worker.isShutdown || context.androidContext == null) {
                    task.cancel(false)
                } else {
                    reply.resumeWith(Result.failure(ExactCallFailure("OperationError", "Too many pictures are waiting.")))
                }
                return@suspendCoroutine
            }
            context.onStop {
                worker.remove(task)
                // ML Kit owns the pixels until its task finishes. Interrupting await would
                // recycle the bitmap while the detector is still reading it.
                task.cancel(false)
            }
        }

    override fun close() = worker.shutdown()
}

private fun detect(context: ExactModuleContext, image: String, limit: Long): DetectedFaces {
    val picture = context.picture(image)
    try {
        context.active()
        val options = FaceDetectorOptions.Builder()
            .setPerformanceMode(FaceDetectorOptions.PERFORMANCE_MODE_ACCURATE)
            .setLandmarkMode(FaceDetectorOptions.LANDMARK_MODE_ALL)
            .setClassificationMode(FaceDetectorOptions.CLASSIFICATION_MODE_ALL)
            .setMinFaceSize(0.1f)
            .build()
        val found = FaceDetection.getClient(options).use { client ->
            Tasks.await(client.process(InputImage.fromBitmap(picture.bitmap, 0)))
        }
        context.active()
        val count = minOf(limit, found.size.toLong()).toInt()
        val largest = found.sortedByDescending { it.boundingBox.width() * it.boundingBox.height() }.take(count)
        return DetectedFaces(largest.map(picture::shape), picture.width, picture.height)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        throw ExactCallFailure("OperationError", "Face detection failed.", e)
    } finally {
        picture.bitmap.recycle()
    }
}
