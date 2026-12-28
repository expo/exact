package exact.modules.exact_media.photo

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.Application
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.os.Bundle
import android.util.Size
import android.view.Surface
import android.view.TextureView
import android.widget.FrameLayout
import android.widget.ImageView
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import exact.android.ExactNativeFactory
import exact.android.ExactNativeInstance
import java.util.UUID
import kotlin.coroutines.suspendCoroutine
import kotlin.math.abs
import kotlin.math.max

private class Shutter : AutoCloseable {
    var active: Finder? = null
    val waiting = linkedSetOf<Finder>()
    override fun close() {
        active = null
        waiting.clear()
    }
}

private fun ExactModuleContext.shutter() = service(Shutter::class.java, ::Shutter)

fun viewfinder(context: ExactModuleContext) = ExactNativeFactory { _, props, events ->
    Finder(context.androidContext as Activity, context.shutter(), events).apply { setProps(props) }
}

private fun unavailable(): Nothing =
    throw ExactCallFailure("CameraUnavailable", "Wait for a live picture in one Viewfinder.")

suspend fun takePhoto(context: ExactModuleContext): String {
    val activity = context.androidContext as Activity
    val shutter = context.shutter()
    return suspendCoroutine { reply ->
        activity.mainExecutor.execute {
            reply.resumeWith(runCatching {
                if (context.stopped) unavailable()
                shutter.active?.capture() ?: unavailable()
            })
        }
    }
}

/** A visible finder owns the lens, including while its first frame is pending. */
internal fun borrowCamera(context: ExactModuleContext, lost: () -> Unit): Triple<CameraDevice, Surface, () -> Unit>? {
    val finder = context.shutter().active ?: return null
    return finder.borrow(lost)
}

private class Finder(
    private val activity: Activity, private val shutter: Shutter, events: ExactNativeEvents,
) : ExactNativeInstance(events), Application.ActivityLifecycleCallbacks {
    private var shown = false
    private var stopped = false
    private var active = false
    private var asking = false
    private var denied = false
    private var facing = "environment"
    private var live: Preview? = null
    private var photo: Pair<String, Bitmap>? = null
    private val still = ImageView(activity).apply { scaleType = ImageView.ScaleType.CENTER_CROP }
    override val view: FrameLayout = object : FrameLayout(activity) {
        override fun onVisibilityAggregated(visible: Boolean) {
            super.onVisibilityAggregated(visible)
            shown = visible
            sync()
        }
        override fun onWindowFocusChanged(focused: Boolean) {
            super.onWindowFocusChanged(focused)
            if (focused) sync()
        }
    }

    init { activity.registerActivityLifecycleCallbacks(this) }

    override fun setProps(props: Map<String, String>) {
        active = props["active"] != "false"
        if (!active) denied = false
        val previous = facing
        facing = props["facingMode"] ?: "environment"
        val src = props["src"].orEmpty()
        val image = photo?.takeIf { it.first == src }
        val expired = src.isNotEmpty() && image == null
        if (image != null) {
            still.setImageBitmap(image.second)
            if (still.parent == null) view.addView(still)
        } else if (still.parent != null || expired) {
            view.removeView(still)
            still.setImageBitmap(null)
            photo = null
        }
        if (expired) active = false
        sync(previous != facing)
        if (expired) refuse("expired")
    }

    private fun allowed() = activity.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    private fun sync(switched: Boolean = false) {
        val wanted = active && shown && !stopped && still.parent == null
        if (wanted && live?.facing == facing) return
        stop()
        if (!wanted) return release()
        if (shutter.active != null && shutter.active !== this) {
            if (shutter.waiting.add(this)) refuse("busy")
            return
        }
        shutter.active = this
        if (asking) return
        if (!allowed()) {
            if (denied) {
                if (switched) refuse("denied")
            } else if (view.hasWindowFocus()) {
                asking = true
                activity.requestPermissions(arrayOf(Manifest.permission.CAMERA), 0)
            }
            return
        }
        val preview = Preview(activity, facing) { source, reason ->
            // Surface creation can fail while TextureView is drawing.
            activity.mainExecutor.execute {
                if (live !== source) return@execute
                stop()
                if (reason != "denied") release()
                refuse(reason)
            }
        }
        live = preview
        view.addView(preview)
    }

    private fun stop() {
        val preview = live ?: return
        live = null
        preview.close()
        view.removeView(preview)
    }

    private fun release() {
        shutter.waiting.remove(this)
        if (shutter.active !== this) return
        shutter.active = null
        // The same turn may still bind the shutter result for review.
        if (still.parent == null && photo != null) {
            val id = photo?.first
            activity.mainExecutor.execute {
                if (live == null && still.parent == null && photo?.first == id) photo = null
            }
        }
        while (shutter.active == null && shutter.waiting.isNotEmpty()) {
            val next = shutter.waiting.first()
            shutter.waiting.remove(next)
            next.sync()
        }
    }

    private fun refuse(reason: String) = events.event("unavailable", reason)

    fun borrow(lost: () -> Unit) = live?.borrow(lost) ?: unavailable()

    fun capture(): String {
        if (!allowed()) throw ExactCallFailure("PermissionDenied", "Allow camera access in Settings.")
        val frame = live?.snapshot() ?: unavailable()
        val id = UUID.randomUUID().toString()
        photo = id to frame
        return id
    }

    override fun destroy() {
        activity.unregisterActivityLifecycleCallbacks(this)
        active = false
        sync()
        still.setImageBitmap(null)
        photo = null
    }

    override fun onActivityResumed(a: Activity) {
        if (a !== activity) return
        stopped = false
        if (asking) {
            asking = false
            denied = active && !allowed()
            if (denied) refuse("denied")
        }
        sync()
    }

    override fun onActivityStopped(a: Activity) {
        if (a === activity) {
            stopped = true
            sync()
        }
    }
    override fun onActivityCreated(a: Activity, state: Bundle?) {}
    override fun onActivityStarted(a: Activity) {}
    override fun onActivityPaused(a: Activity) {}
    override fun onActivitySaveInstanceState(a: Activity, state: Bundle) {}
    override fun onActivityDestroyed(a: Activity) {}
}

/** A fresh texture per lens keeps an old frame out of the next capture. */
private class Preview(
    private val activity: Activity, val facing: String, private val refuse: (Preview, String) -> Unit,
) : TextureView(activity), TextureView.SurfaceTextureListener {
    private var device: CameraDevice? = null
    private var target: Surface? = null
    private var size: Size? = null
    private var rotation = 0
    private var ready = false
    private var recording: Pair<Surface, () -> Unit>? = null
    private var retired: SurfaceTexture? = null

    // A Camera2 session fixes its outputs at creation. The recorder replaces the preview
    // request with one targeting both surfaces, then hands this same device back.
    fun borrow(lost: () -> Unit): Triple<CameraDevice, Surface, () -> Unit> {
        val camera = device ?: unavailable()
        val surface = target ?: unavailable()
        if (!ready || recording != null) unavailable()
        recording = surface to lost
        return Triple(camera, surface) {
            activity.mainExecutor.execute {
                recording = null
                if (surface !== target) {
                    camera.close()
                    surface.release()
                    retired?.release()
                    retired = null
                    return@execute
                }
                try {
                    configure(camera, surface)
                } catch (_: Exception) { fail("failed") }
            }
        }
    }

    init {
        isOpaque = false
        surfaceTextureListener = this
    }

    fun close() {
        ready = false
        val camera = device
        val surface = target ?: return
        device = null
        target = null
        // The video thread closes the repeating session before returning both resources.
        val loan = recording
        if (loan != null && loan.first === surface) return loan.second()
        camera?.close()
        surface.release()
    }

    private fun fail(reason: String) {
        close()
        refuse(this, reason)
    }

    private fun choose(manager: CameraManager): Triple<String, CameraCharacteristics, Size>? {
        val lens = if (facing == "user") CameraMetadata.LENS_FACING_FRONT else CameraMetadata.LENS_FACING_BACK
        for (id in manager.cameraIdList) {
            val info = manager.getCameraCharacteristics(id)
            if (info[CameraCharacteristics.LENS_FACING] != lens) continue
            val capabilities = info[CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES] ?: continue
            if (CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE !in capabilities) continue
            val size = info[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]
                ?.getOutputSizes(SurfaceTexture::class.java)
                ?.minByOrNull { abs(it.width * it.height - 1280 * 720) } ?: continue
            return Triple(id, info, size)
        }
        return null
    }

    @SuppressLint("MissingPermission")
    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
        try {
            val manager = activity.getSystemService(CameraManager::class.java)
            val (id, info, buffer) = choose(manager) ?: return fail("missing")
            texture.setDefaultBufferSize(buffer.width, buffer.height)
            val turn = info[CameraCharacteristics.SENSOR_ORIENTATION] ?: 0
            size = if (turn % 180 == 0) buffer else Size(buffer.height, buffer.width)
            place()
            val surface = Surface(texture)
            target = surface
            manager.openCamera(id, activity.mainExecutor, object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) {
                    if (surface !== target) return camera.close()
                    device = camera
                    try {
                        configure(camera, surface)
                    } catch (_: Exception) { fail("failed") }
                }

                override fun onDisconnected(camera: CameraDevice) = lost(camera)
                override fun onError(camera: CameraDevice, error: Int) = lost(camera)
                private fun lost(camera: CameraDevice) {
                    if (surface === target) {
                        // An error can replace onOpened.
                        device = camera
                        fail("failed")
                    } else if (recording?.first !== surface) camera.close()
                }
            })
        } catch (_: SecurityException) { fail("denied") }
        catch (_: Exception) { fail("failed") }
    }

    private fun configure(camera: CameraDevice, surface: Surface) {
        camera.createCaptureSession(SessionConfiguration(
            SessionConfiguration.SESSION_REGULAR, listOf(OutputConfiguration(surface)), activity.mainExecutor,
            object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(session: CameraCaptureSession) {
                    if (surface !== target) return session.close()
                    try {
                        val request = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                        request.addTarget(surface)
                        session.setRepeatingRequest(request.build(), null, null)
                    } catch (_: Exception) { fail("failed") }
                }
                override fun onConfigureFailed(session: CameraCaptureSession) {
                    if (surface === target) fail("failed")
                }
            },
        ))
    }

    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
        close()
        if (recording == null || retired != null) return true
        retired = texture
        return false
    }

    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, w: Int, h: Int) = place()
    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {
        val turn = (display?.rotation ?: return) * 90
        if (rotation != turn) place()
        ready = target != null
    }

    // TextureView copies the whole buffer. Keep the same dimensions and turn as the live image.
    fun snapshot(): Bitmap? {
        val picture = size ?: return null
        if (!ready) return null
        val frame = getBitmap(picture.width, picture.height) ?: return null
        if (rotation == 0) return frame
        val turn = Matrix().apply { postRotate(-rotation.toFloat()) }
        return Bitmap.createBitmap(frame, 0, 0, frame.width, frame.height, turn, false)
    }

    private fun place() {
        val picture = size ?: return
        if (width <= 0 || height <= 0) return
        rotation = (display?.rotation ?: return) * 90
        val x = width / 2f
        val y = height / 2f
        val (w, h) = if (rotation % 180 == 0) picture.width to picture.height else picture.height to picture.width
        val scale = max(width.toFloat() / w, height.toFloat() / h)
        setTransform(Matrix().apply {
            setScale(picture.width.toFloat() / width, picture.height.toFloat() / height, x, y)
            postRotate(-rotation.toFloat(), x, y)
            postScale(scale, scale, x, y)
        })
    }
}
