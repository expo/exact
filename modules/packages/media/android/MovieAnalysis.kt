package exact.modules.exact_media

import android.app.Activity
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.media.Image
import android.media.ImageReader
import android.media.MediaRecorder
import android.os.Handler
import android.os.HandlerThread
import android.util.Range
import android.util.Size
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

private class Analyzer : AutoCloseable {
    val active = AtomicReference<((Image) -> Unit)?>(null)
    override fun close() = active.set(null)
}

private fun ExactModuleContext.analyzer() = service(Analyzer::class.java, ::Analyzer)

/** Attach before starting a take. The image is borrowed until the callback returns. */
fun attachVideoAnalyzer(context: ExactModuleContext, analyze: (Image) -> Unit): AutoCloseable {
    val slot = context.analyzer().active
    val observer: (Image) -> Unit = { analyze(it) }
    if (!slot.compareAndSet(null, observer)) {
        throw ExactCallFailure("AnalyzerBusy", "Close the previous video analyzer first.")
    }
    return AutoCloseable { slot.compareAndSet(observer, null) }
}

internal class Take(context: ExactModuleContext, activity: Activity, thread: Handler, wish: MovieWish, file: File) :
    SharedTake(context, activity, thread, wish, file) {
    private var retry: (() -> Unit)? = null
    private var frames: Frames? = null

    override fun choose(manager: CameraManager) {
        val slot = context.analyzer().active
        val observer = slot.get() ?: return super.choose(manager)
        val lease = preview ?: throw ExactCallFailure("CameraUnavailable", "Open a Viewfinder before analyzing video.")
        val traits = manager.getCameraCharacteristics(lease.camera.id)
        val map = traits[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP] ?: unsupported()
        val sizes = map.getOutputSizes(ImageFormat.YUV_420_888).orEmpty()
            .filter { it.width <= 640 && it.height <= 480 }
            .sortedByDescending { it.width * it.height }
        if (sizes.isEmpty()) unsupported()
        val (range, movie) = prepare(traits)
        val frames = Frames(thread, slot, observer)
        this.frames = frames
        fun bind(size: Size, rate: Range<Int>) {
            configure(lease.camera, rate, listOf(lease.surface, output, frames.open(size)))
        }
        val alternatives = sizes.iterator()
        fun next() {
            if (alternatives.hasNext()) bind(alternatives.next(), range)
            else {
                val smaller = map.getOutputSizes(MediaRecorder::class.java).orEmpty().filter {
                    it.width <= 640 && it.height <= 480 && it.width * it.height < movie.width * movie.height
                }
                val format = recordingFormat(traits, smaller) ?: unsupported()
                retry = ::unsupported
                releaseRecorder()
                prepareRecorder(traits, format)
                bind(sizes.last(), format.first)
            }
        }
        retry = ::next
        next()
    }

    private fun unsupported(): Nothing = throw ExactCallFailure(
        "UnsupportedVideoAnalysis", "This camera cannot supply all three outputs. Close the analyzer and record again.",
    )

    override fun refused() {
        val again = retry ?: return super.refused()
        again()
    }

    override fun release() {
        retry = null
        frames?.close()
        frames = null
        super.release()
    }
}

/** Drain even after detach or while the package is busy. A full reader stalls every output. */
private class Frames(
    private val camera: Handler,
    private val slot: AtomicReference<((Image) -> Unit)?>,
    private val observer: (Image) -> Unit,
) : AutoCloseable {
    private val busy = AtomicBoolean()
    private val worker = Handler(HandlerThread("exact-analysis").apply { start() }.looper)
    private var reader: ImageReader? = null

    fun open(size: Size): android.view.Surface {
        reader?.setOnImageAvailableListener(null, null)
        reader?.close()
        val images = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 3)
        reader = images
        images.setOnImageAvailableListener(::receive, camera)
        return images.surface
    }

    private fun receive(source: ImageReader) {
        if (source !== reader) return
        val image = source.acquireLatestImage() ?: return
        if (slot.get() !== observer || !busy.compareAndSet(false, true)) {
            image.close()
            return
        }
        worker.post {
            try {
                image.use { if (slot.get() === observer) observer(it) }
            } catch (error: Exception) {
                slot.compareAndSet(observer, null)
                android.util.Log.e("ExactMedia", "Detached a video analyzer that threw", error)
            } finally {
                busy.set(false)
            }
        }
    }

    override fun close() {
        val images = reader
        reader = null
        images?.setOnImageAvailableListener(null, null)
        // The worker may still be reading a plane of the last image.
        worker.post { images?.close() }
        worker.looper.quitSafely()
    }
}
