package exact.modules.exact_media.photo

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraManager
import android.view.TextureView
import android.widget.FrameLayout
import android.widget.ImageView
import exact.android.ExactModule
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine
import org.json.JSONArray
import org.json.JSONObject

fun main() {
    val activity = Activity()
    val context = ExactModuleContext(androidContext = activity)
    val requests = mutableListOf<String>()
    activity.request = { requests.add(it) }
    val events = ExactNativeEvents({ _, _ -> }, { _, _, _ -> })
    val module = object : ExactModule(context) {}
    val finder = viewfinder(context).create(module, emptyMap(), events)
    val view = finder.view as FrameLayout
    val life = activity.watchers.single()
    fun reason(): String {
        val event = JSONObject.sent.single()
        JSONObject.sent.clear()
        check(event["exact:event"] == "unavailable")
        return (event["args"] as JSONArray).getString(0)
    }
    fun capture(): Result<String> {
        var answer: Result<String>? = null
        suspend { takePhoto(context) }.startCoroutine(Continuation(EmptyCoroutineContext) { answer = it })
        return checkNotNull(answer)
    }
    view.onVisibilityAggregated(true)
    life.onActivityResumed(activity)
    check(reason() == "denied")
    finder.setProps(mapOf("facing" to "user"))
    check(requests == listOf("android.permission.CAMERA"))
    check(reason() == "denied")
    finder.setProps(mapOf("facing" to "user"))
    check(JSONObject.sent.isEmpty() && capture().isFailure)
    finder.setProps(mapOf("active" to "false"))
    activity.granted.add(requests.single())

    val texture = SurfaceTexture()
    fun open(facing: String): TextureView {
        finder.setProps(mapOf("facing" to facing))
        val preview = view.children.single() as TextureView
        preview.surfaceTextureListener!!.onSurfaceTextureAvailable(texture, preview.width, preview.height)
        return preview
    }
    val lenses = CameraManager.cameras
    CameraManager.cameras = lenses - "1"
    open("user")
    check(reason() == "missing" && capture().isFailure)
    CameraManager.cameras = lenses
    for ((lens, id) in listOf("environment" to "0", "user" to "1")) {
        val preview = open(lens)
        val camera = checkNotNull(CameraManager.last)
        check(camera.id == id && !camera.closed && camera.target != null)
        val listener = preview.surfaceTextureListener!!
        check(capture().isFailure)
        val normal = checkNotNull(preview.placement)
        check(normal.x == 1f && normal.y == 640f / 300)
        preview.width = 0
        listener.onSurfaceTextureSizeChanged(texture, 0, 300)
        check(preview.placement === normal)
        preview.width = 360
        preview.display!!.rotation = 1
        listener.onSurfaceTextureUpdated(texture)
        check(preview.placement?.angle == -90f)
        val photo = capture().getOrThrow()
        finder.setProps(mapOf("src" to photo))
        val review = view.children.single() as ImageView
        check(review.scaleType == ImageView.ScaleType.CENTER_CROP && review.image == Bitmap(720, 1280, -90f))
        check(camera.closed && capture().isFailure)
        preview.display = null
        listener.onSurfaceTextureUpdated(texture)
        listener.onSurfaceTextureSizeChanged(texture, 360, 300)
        if (lens == "user") {
            finder.setProps(mapOf("src" to "expired"))
            check(reason() == "expired")
            check(view.children.isEmpty() && review.image == null)
        }
        finder.setProps(emptyMap())
        check(review.image == null)
        finder.setProps(mapOf("src" to photo))
        check(reason() == "expired")
    }
    open("environment")
    life.onActivityStopped(activity)
    check(CameraManager.last!!.closed && view.children.isEmpty() && capture().isFailure)
    life.onActivityResumed(activity)
    check(view.children.single() is TextureView)
    finder.destroy()
    context.close()
    check(view.children.isEmpty() && activity.watchers.isEmpty())
}
