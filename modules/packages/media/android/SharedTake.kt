package exact.modules.exact_media

import android.app.Activity
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.os.Handler
import android.view.Surface
import exact.android.ExactModuleContext
import exact.modules.exact_media.photo.borrowCamera
import java.io.File
import java.util.concurrent.CompletableFuture
import kotlin.coroutines.Continuation

internal class PreviewLease(
    val camera: CameraDevice, val surface: Surface, val started: ((CaptureRequest) -> Unit)?,
    val release: (CompletableFuture<Unit>) -> Unit,
)

/** The preview owns the camera. The recorder owns only the session with both outputs. */
internal open class SharedTake(context: ExactModuleContext, activity: Activity, thread: Handler, wish: MovieWish, file: File) :
    MovieTake(context, activity, thread, wish, file) {
    protected var preview: PreviewLease? = null
        private set
    private var session: CameraCaptureSession? = null
    private var restored: CompletableFuture<Unit>? = null

    override suspend fun open() {
        val lease = borrowCamera(context) { thread.post { end() } }
        preview = lease
        super.open()
    }

    override fun choose(manager: CameraManager) {
        val lease = preview ?: return super.choose(manager)
        val range = prepare(manager.getCameraCharacteristics(lease.camera.id)).first
        configure(lease.camera, range, listOf(lease.surface, output))
    }

    override fun record(session: CameraCaptureSession, request: CaptureRequest) {
        if (preview != null) this.session = session
        super.record(session, request)
        preview?.started?.invoke(request)
    }

    override fun closeCamera() {
        session?.close()
        session = null
        super.closeCamera()
    }

    override fun release() {
        super.release()
        val lease = preview ?: return
        preview = null
        restored = CompletableFuture<Unit>().also(lease.release)
    }

    override fun deliver(reply: Continuation<RecordingOutput>, output: RecordingOutput) {
        val picture = restored ?: return super.deliver(reply, output)
        picture.whenComplete { _, error ->
            if (error == null) reply.resumeWith(Result.success(output))
            else reply.resumeWith(Result.failure(error))
        }
    }
}
